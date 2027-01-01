#![cfg_attr(target_os = "android", allow(dead_code))]

#[macro_use]
mod i18n;
#[macro_use]
mod report;

mod app;
#[cfg(target_os = "android")]
mod camera;
mod domain;
#[cfg(target_os = "android")]
mod downloads;
mod error;
#[cfg(target_os = "android")]
mod import_picker;
mod language;
mod limits;
#[cfg(target_os = "android")]
mod notify;
#[cfg(target_os = "windows")]
#[path = "notify_windows.rs"]
mod notify;
#[cfg(target_os = "android")]
mod ocr;
#[cfg(target_os = "android")]
mod platform;
mod print;
#[cfg(target_os = "android")]
mod scan;
mod secrets;
mod sheets;
#[cfg(feature = "screenshots")]
mod shots;
mod storage;
mod sync;
#[cfg(test)]
mod test_dav;
#[cfg(all(test, not(target_os = "android")))]
mod ui_tests;
mod warn;
#[cfg(target_os = "android")]
mod widget;
#[cfg(not(target_os = "android"))]
mod window_state;

use app::state::{App, lock_app};
use app::views::Views;
use domain::data::AppState;
use std::sync::{Arc, Mutex};
use storage::{
    backup_on_exit, first_start_of_the_day, load_config, load_local, set_aside_unreadable_config,
    take_failed_backup,
};

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod slint_ui {
    slint::include_modules!();
}
pub use slint_ui::*;

/// Refresh function for a view (recomputes a Slint model from the current
/// application state and pushes it to the UI).
///
/// `Arc` (not `Rc`) + `Send + Sync`: these closures are also called from
/// background threads (the WebDAV connection test in particular), through
/// `std::thread::spawn` / `slint::invoke_from_event_loop`, which require
/// `Send` closures.
pub type RefreshFn = Arc<dyn Fn() + Send + Sync>;
/// Function that shows a temporary toast (same constraints as above).
pub type ToastFn = Arc<dyn Fn(&str) + Send + Sync>;

// ── Entry points ──────────────────────────────────────────────────────────────

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    if let Some(path) = app.internal_data_path() {
        storage::set_android_data_dir(path);
    }
    platform::init(app.clone());
    if let Err(e) = slint::android::init(app) {
        report!("Failed to initialize Android: {e}");
        return;
    }
    run();
}

// ── Run ───────────────────────────────────────────────────────────────────────

pub fn run() {
    let unreadable = set_aside_unreadable_config();
    let config = load_config();
    // Shown right away, the servers are read once the window is there
    let mut state = load_local(&config).unwrap_or_else(AppState::with_defaults);
    state.migrate();
    if cfg!(target_os = "android") && first_start_of_the_day(&config) {
        let (config, state) = (config.clone(), state.clone());
        std::thread::spawn(move || backup_on_exit(&config, &state));
    }
    let connecting = config.sync_configured();

    let app_state = Arc::new(Mutex::new(App {
        opening: connecting.then(|| (config.active_profile.clone(), state.clone())),
        connecting,
        state,
        config: config.clone(),
        dav_ok: false,
        uploads: sync::upload::Uploader::default(),
        ctx_target: None,
        meal_target: -1,
        category_edit: String::new(),
        expiry_edit_key: String::new(),
        expiry_edit_lot: -1,
        bought: app::state::Bought::new(),
        session_states: std::collections::HashMap::new(),
        conflicts: std::collections::HashMap::new(),
    }));

    #[cfg(feature = "screenshots")]
    shots::seed(&app_state);

    #[cfg(not(target_os = "android"))]
    match slint::BackendSelector::new()
        .backend_name("winit".into())
        .select()
    {
        Ok(()) => {
            if let Err(e) = slint::set_xdg_app_id("io.github.promethyxx.Oxyshop") {
                report!("Failed to set the application id: {e}");
            }
        }
        Err(e) => report!("Failed to select the winit backend: {e}"),
    }

    let ui = match AppWindow::new() {
        Ok(w) => w,
        Err(e) => {
            report!("Failed to create the application window: {e}");
            std::process::exit(1);
        }
    };

    #[cfg(target_os = "android")]
    ui.set_status_bar_height(48.0);

    ui.set_app_version(env!("CARGO_PKG_VERSION").into());

    language::apply(&ui, &config.prefs.language);
    ui.global::<crate::ConfigStore>()
        .set_language_names(language::names());
    ui.global::<crate::ConfigStore>()
        .set_language_index(language::index(&config.prefs.language));

    let views = Views::new(&ui, &app_state);
    populate_initial(&ui, &app_state, &views);
    wire(&ui, &app_state, &views);
    warn::watch(&ui);
    if take_failed_backup(&config) {
        warn::user(format!("⚠️ {}", t!("backup_failed")));
    }
    if let Some(file) = unreadable {
        make_toast(&ui)(&format!("⚠️ {}", t!("config_unreadable", file = file)));
    }
    warn::tell_pending();
    if connecting {
        lock_app(&app_state).uploads.save(config.clone());
        app::profiles::resync(&ui, &app_state, views.all());
    }
    #[cfg(target_os = "android")]
    scan::setup(&ui);
    #[cfg(any(target_os = "android", target_os = "windows"))]
    {
        ui.global::<crate::ConfigStore>().set_notify_available(true);
        let app = app_state.clone();
        slint::Timer::single_shot(std::time::Duration::from_millis(800), move || {
            notify::apply(&lock_app(&app));
        });
    }

    #[cfg(all(not(target_os = "android"), not(feature = "screenshots")))]
    window_state::restore(&ui);

    #[cfg(feature = "screenshots")]
    let _shots = shots::start(&ui, views.all().to_vec());

    if let Err(e) = ui.run() {
        report!("UI event loop error: {e}");
        std::process::exit(1);
    }
}

/// Connects every callback of the window and returns the functions that redraw it.
fn wire(ui: &AppWindow, app_state: &Arc<Mutex<App>>, views: &Views) {
    let toast = make_toast(ui);
    watch_uploads(ui, app_state, views, &toast);
    app::conflicts::setup(ui, app_state, views);
    app::data::setup(ui, app_state, views, &toast);
    app::expiry::setup(ui, app_state, views, &toast);
    print::setup(ui, app_state, &toast);
    app::config::setup(ui, app_state, views, &toast);
    app::categories::setup(ui, app_state, views, &toast);
    app::wishlist::setup(ui, app_state, views, &toast);
    app::nextcloud::setup(ui, app_state, views, &toast);
    app::cloud::setup(ui, app_state, views, &toast);
    app::profiles::setup(ui, app_state, views, &toast);
}

/// Exchanges the data after each save and shows what came of it.
fn watch_uploads(ui: &AppWindow, app_state: &Arc<Mutex<App>>, views: &Views, toast: &ToastFn) {
    let ui_weak = ui.as_weak();
    let app = Arc::downgrade(app_state);
    let views = views.clone();
    let toast = toast.clone();
    lock_app(app_state).uploads.run_with(move |config| {
        let Some(arc) = app.upgrade() else { return };
        let result = app::state::exchange(&arc, &config);
        if let Err(e) = &result {
            report!("sync: {e}");
        }
        let app = app.clone();
        let ui_weak = ui_weak.clone();
        let views = views.clone();
        let toast = toast.clone();
        // Fails only once the window is gone
        let _ = slint::invoke_from_event_loop(move || {
            let Some(app) = app.upgrade() else { return };
            let changed = matches!(result, Ok(true));
            let succeeded = result.is_ok();
            let failure = lock_app(&app).synced(result.map(|_| ()));
            if changed {
                for redraw in views.all() {
                    redraw();
                }
            } else {
                // The badge and the conflicts
                (views.sync)();
            }
            if let Some(e) = failure {
                toast(&format!("⚠️ {e}"));
            }
            // Waits for an up to date copy, as at startup
            if succeeded && let Some(ui) = ui_weak.upgrade() {
                app::expiry::remove_expired(&ui, &app, &views.stock, &views.courses);
            }
        });
    });
}

// ── Initial population + shared closures ────────────────────────────────────

fn populate_initial(ui: &AppWindow, app_state: &Arc<Mutex<App>>, views: &Views) {
    for redraw in views.all() {
        redraw();
    }
    let st = lock_app(app_state);
    ui.set_cat_icons(app::categories::icon_model());
    ui.set_cat_colors(app::categories::color_model());
    ui.global::<crate::ConfigStore>()
        .set_cfg_url(st.config.servers.url.clone().into());
    ui.global::<crate::ConfigStore>()
        .set_cfg_user(st.config.servers.user.clone().into());
    ui.global::<crate::ConfigStore>()
        .set_cfg_pass(st.config.servers.pass.clone().into());
    ui.global::<crate::ConfigStore>()
        .set_extras(app::config::extra_model(&st.config));

    ui.global::<crate::ConfigStore>()
        .set_cfg_backup_local(st.config.prefs.backup_local);
    ui.global::<crate::ConfigStore>()
        .set_cfg_backup_webdav(st.config.prefs.backup_webdav);
    ui.global::<crate::ConfigStore>()
        .set_cfg_data_dir_display(st.config.data_dir_display().into());
    ui.global::<crate::ConfigStore>()
        .set_cfg_backup_dir_display(st.config.backup_dir_display().into());
    ui.global::<crate::ConfigStore>()
        .set_cfg_data_dir_edit(st.config.data_dir.clone().into());

    ui.global::<crate::ConfigStore>()
        .set_cfg_tab_menu(st.config.prefs.tab_menu);
    ui.global::<crate::ConfigStore>()
        .set_cfg_tab_stock(st.config.prefs.tab_stock);
    ui.global::<crate::ConfigStore>()
        .set_cfg_tab_courses(st.config.prefs.tab_courses);
    ui.global::<crate::ConfigStore>()
        .set_cfg_tab_wishlist(st.config.prefs.tab_wishlist);
    ui.global::<crate::ConfigStore>()
        .set_cfg_notify_enabled(st.config.prefs.notify_enabled);
    ui.global::<crate::ConfigStore>()
        .set_cfg_notify_days(st.config.prefs.notify_days);
    ui.global::<crate::ConfigStore>()
        .set_cfg_notify_hour(st.config.prefs.notify_hour);
    ui.set_current_tab(if st.config.prefs.tab_stock {
        Tab::Stock
    } else if st.config.prefs.tab_menu {
        Tab::Menu
    } else if st.config.prefs.tab_courses {
        Tab::Courses
    } else if st.config.prefs.tab_wishlist {
        Tab::Wishlist
    } else {
        Tab::Config
    });
}

fn make_toast(ui: &AppWindow) -> ToastFn {
    let ui_weak = ui.as_weak();
    Arc::new(move |msg: &str| {
        let Some(ui) = ui_weak.upgrade() else { return };
        ui.set_toast_msg(msg.into());
        ui.set_toast_show(true);
        let ui_w2 = ui_weak.clone();
        slint::Timer::single_shot(std::time::Duration::from_millis(2000), move || {
            if let Some(u) = ui_w2.upgrade() {
                u.set_toast_show(false);
            }
        });
    })
}
