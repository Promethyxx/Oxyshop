#![cfg_attr(target_os = "android", allow(dead_code))]

#[macro_use]
mod i18n;

mod callbacks_categories;
mod callbacks_cloud;
mod callbacks_config;
mod callbacks_conflicts;
mod callbacks_data;
mod callbacks_expiry;
mod callbacks_nextcloud;
mod callbacks_profiles;
mod callbacks_wishlist;
#[cfg(target_os = "android")]
mod camera;
mod categories;
mod cloud;
mod data;
#[cfg(target_os = "android")]
mod dates;
#[cfg(target_os = "android")]
mod downloads;
mod dropbox;
mod expiry;
mod google;
#[cfg(target_os = "android")]
mod import_picker;
mod language;
mod limits;
mod merge;
mod nextcloud;
#[cfg(target_os = "android")]
mod notify;
#[cfg(target_os = "windows")]
#[path = "notify_windows.rs"]
mod notify;
mod oauth;
#[cfg(target_os = "android")]
mod ocr;
mod onedrive;
#[cfg(target_os = "android")]
mod platform;
mod print;
mod profiles;
#[cfg(any(target_os = "android", target_os = "windows", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod reminder;
#[cfg(target_os = "android")]
mod scan;
mod secrets;
mod sheets;
#[cfg(feature = "screenshots")]
mod shots;
mod state;
mod stock;
mod storage;
#[cfg(test)]
mod test_dav;
#[cfg(all(test, not(target_os = "android")))]
mod ui_tests;
mod upload;
mod warn;
#[cfg(target_os = "android")]
mod widget;
#[cfg(not(target_os = "android"))]
mod window_state;
mod wishlist;

use data::AppState;
use state::{
    App, lock_app, make_cat_rows, make_categories, make_course_cats, make_dated, make_meals,
    make_offstock, make_wishes,
};
use std::sync::{Arc, Mutex};
use storage::{
    backup_on_exit, first_start_of_the_day, load_config, load_local, set_aside_unreadable_config,
    take_failed_backup,
};
use wishlist::{WishColumn, WishGrouping};

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod ui {
    slint::include_modules!();
}
pub use ui::*;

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
        eprintln!("Failed to initialize Android: {e}");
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
        uploads: upload::Uploader::default(),
        ctx_target: None,
        meal_target: -1,
        category_edit: String::new(),
        expiry_edit_key: String::new(),
        expiry_edit_lot: -1,
        bought: state::Bought::new(),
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
                eprintln!("Failed to set the application id: {e}");
            }
        }
        Err(e) => eprintln!("Failed to select the winit backend: {e}"),
    }

    let ui = match AppWindow::new() {
        Ok(w) => w,
        Err(e) => {
            eprintln!("Failed to create the application window: {e}");
            std::process::exit(1);
        }
    };

    #[cfg(target_os = "android")]
    ui.set_status_bar_height(48.0);

    ui.set_app_version(env!("CARGO_PKG_VERSION").into());

    language::apply(&ui, &config.language);
    ui.global::<crate::ConfigStore>()
        .set_language_names(language::names());
    ui.global::<crate::ConfigStore>()
        .set_language_index(language::index(&config.language));

    populate_initial(&ui, &app_state);

    let refreshes = wire(&ui, &app_state);
    warn::watch(&ui);
    if take_failed_backup(&config) {
        warn::user(format!("⚠️ {}", t!("backup_failed")));
    }
    if let Some(file) = unreadable {
        make_toast(&ui)(&format!("⚠️ {}", t!("config_unreadable", file = file)));
    }
    if connecting {
        lock_app(&app_state).uploads.save(config.clone());
        callbacks_profiles::resync(&ui, &app_state, &refreshes);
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
    let _shots = shots::start(&ui, refreshes.to_vec());

    if let Err(e) = ui.run() {
        eprintln!("UI event loop error: {e}");
        std::process::exit(1);
    }
}

/// Connects every callback of the window and returns the functions that redraw it.
fn wire(ui: &AppWindow, app_state: &Arc<Mutex<App>>) -> [RefreshFn; 4] {
    let refresh_stock = make_refresh_stock(ui, app_state);
    let refresh_courses = make_refresh_courses(ui, app_state);
    let refresh_meals = make_refresh_meals(ui, app_state);
    let refresh_sync = make_refresh_sync(ui, app_state);
    let toast = make_toast(ui);
    let refresh_all = [
        refresh_stock.clone(),
        refresh_courses.clone(),
        refresh_meals.clone(),
        refresh_sync.clone(),
    ];
    watch_uploads(ui, app_state, &refresh_all, &toast);
    callbacks_conflicts::setup(ui, app_state, &refresh_all);

    callbacks_data::setup(
        ui,
        app_state,
        &refresh_stock,
        &refresh_courses,
        &refresh_meals,
        &toast,
    );
    callbacks_expiry::setup(ui, app_state, &refresh_stock, &refresh_courses, &toast);
    print::setup(ui, app_state, &toast);
    callbacks_config::setup(
        ui,
        app_state,
        &refresh_stock,
        &refresh_courses,
        &refresh_meals,
        &refresh_sync,
        &toast,
    );
    callbacks_categories::setup(ui, app_state, &refresh_stock, &refresh_courses, &toast);
    callbacks_wishlist::setup(ui, app_state, &refresh_stock, &refresh_courses, &toast);
    callbacks_nextcloud::setup(
        ui,
        app_state,
        &[
            &refresh_stock,
            &refresh_courses,
            &refresh_meals,
            &refresh_sync,
        ],
        &toast,
    );
    callbacks_cloud::setup(
        ui,
        app_state,
        &[
            &refresh_stock,
            &refresh_courses,
            &refresh_meals,
            &refresh_sync,
        ],
        &toast,
    );
    callbacks_profiles::setup(
        ui,
        app_state,
        &[
            &refresh_stock,
            &refresh_courses,
            &refresh_meals,
            &refresh_sync,
        ],
        &toast,
    );
    [refresh_stock, refresh_courses, refresh_meals, refresh_sync]
}

/// Exchanges the data after each save and shows what came of it.
fn watch_uploads(
    ui: &AppWindow,
    app_state: &Arc<Mutex<App>>,
    refreshers: &[RefreshFn],
    toast: &ToastFn,
) {
    let ui_weak = ui.as_weak();
    let app = Arc::downgrade(app_state);
    let refreshers = refreshers.to_vec();
    let toast = toast.clone();
    lock_app(app_state).uploads.run_with(move |config| {
        let Some(arc) = app.upgrade() else { return };
        let result = state::exchange(&arc, &config);
        if let Err(e) = &result {
            eprintln!("sync: {e}");
        }
        let app = app.clone();
        let ui_weak = ui_weak.clone();
        let refreshers = refreshers.clone();
        let toast = toast.clone();
        // Fails only once the window is gone
        let _ = slint::invoke_from_event_loop(move || {
            let Some(app) = app.upgrade() else { return };
            let changed = matches!(result, Ok(true));
            let succeeded = result.is_ok();
            let failure = lock_app(&app).synced(result.map(|_| ()));
            // The last one redraws the badge and the conflicts
            let first = if changed { 0 } else { refreshers.len() - 1 };
            for refresh in refreshers.iter().skip(first) {
                refresh();
            }
            if let Some(e) = failure {
                toast(&format!("⚠️ {e}"));
            }
            // Waits for an up to date copy, as at startup
            if succeeded && let (Some(ui), [stock, courses, ..]) = (ui_weak.upgrade(), &*refreshers)
            {
                callbacks_expiry::remove_expired(&ui, &app, stock, courses);
            }
        });
    });
}

// ── Initial population + shared closures ────────────────────────────────────

fn populate_initial(ui: &AppWindow, app_state: &Arc<Mutex<App>>) {
    let st = lock_app(app_state);
    let cats = make_categories(&st.state, "", st.config.date_year_first);

    ui.global::<crate::StockStore>().set_categories(cats);
    ui.set_cat_rows(make_cat_rows(&st.state));
    set_wishes(ui, &st.state);
    ui.global::<crate::ConfigStore>()
        .set_cfg_tolerance_str(st.state.default_tolerance.value.to_string().into());
    ui.global::<crate::ConfigStore>()
        .set_cfg_tolerance_unit(st.state.default_tolerance.unit_index());
    ui.set_cat_icons(callbacks_categories::icon_model());
    ui.set_cat_colors(callbacks_categories::color_model());
    ui.global::<crate::StockStore>()
        .set_stat_total(st.state.stock.len() as i32);
    ui.global::<crate::StockStore>()
        .set_stat_ok(st.state.stock.iter().filter(|i| i.qty >= i.obj).count() as i32);
    ui.global::<crate::StockStore>().set_stat_low(
        st.state
            .stock
            .iter()
            .filter(|i| i.qty > 0 && i.qty < i.obj)
            .count() as i32,
    );
    ui.global::<crate::StockStore>().set_stat_empty(
        st.state
            .stock
            .iter()
            .filter(|i| i.qty <= 0 && i.obj > 0)
            .count() as i32,
    );

    set_courses(ui, &st, "");

    ui.global::<crate::MenuStore>()
        .set_meals(make_meals(&st.state.meals));

    ui.global::<crate::ConfigStore>()
        .set_cfg_url(st.config.url.clone().into());
    ui.global::<crate::ConfigStore>()
        .set_cfg_user(st.config.user.clone().into());
    ui.global::<crate::ConfigStore>()
        .set_cfg_pass(st.config.pass.clone().into());
    ui.global::<crate::ConfigStore>()
        .set_extras(callbacks_config::extra_model(&st.config));

    ui.global::<crate::ConfigStore>()
        .set_cfg_backup_local(st.config.backup_local);
    ui.global::<crate::ConfigStore>()
        .set_cfg_backup_webdav(st.config.backup_webdav);
    ui.global::<crate::ConfigStore>()
        .set_cfg_data_dir_display(st.config.data_dir_display().into());
    ui.global::<crate::ConfigStore>()
        .set_cfg_backup_dir_display(st.config.backup_dir_display().into());
    ui.global::<crate::ConfigStore>()
        .set_cfg_data_dir_edit(st.config.data_dir.clone().into());

    ui.global::<crate::ConfigStore>()
        .set_cfg_tab_menu(st.config.tab_menu);
    ui.global::<crate::ConfigStore>()
        .set_cfg_tab_stock(st.config.tab_stock);
    ui.global::<crate::ConfigStore>()
        .set_cfg_tab_courses(st.config.tab_courses);
    ui.global::<crate::ConfigStore>()
        .set_cfg_tab_wishlist(st.config.tab_wishlist);
    ui.global::<crate::ConfigStore>()
        .set_cfg_notify_enabled(st.config.notify_enabled);
    ui.global::<crate::ConfigStore>()
        .set_cfg_notify_days(st.config.notify_days);
    ui.global::<crate::ConfigStore>()
        .set_cfg_notify_hour(st.config.notify_hour);
    ui.set_current_tab(if st.config.tab_stock {
        Tab::Stock
    } else if st.config.tab_menu {
        Tab::Menu
    } else if st.config.tab_courses {
        Tab::Courses
    } else if st.config.tab_wishlist {
        Tab::Wishlist
    } else {
        Tab::Config
    });

    ui.set_sync_state(st.sync_state_int());
    ui.set_sync_label(st.sync_label());
    ui.global::<crate::ConfigStore>()
        .set_keystore_warning(keystore_warning());
    callbacks_conflicts::show(ui, &st);
}

fn set_wishes(ui: &AppWindow, state: &AppState) {
    ui.global::<crate::WishlistStore>().set_wishes(make_wishes(
        state,
        WishGrouping::from_index(ui.global::<crate::WishlistStore>().get_wish_group()),
        WishColumn::from_index(ui.global::<crate::WishlistStore>().get_wish_sort_col()),
        ui.global::<crate::WishlistStore>().get_wish_sort_desc(),
    ));
}

fn make_refresh_stock(ui: &AppWindow, app_state: &Arc<Mutex<App>>) -> RefreshFn {
    let ui_weak = ui.as_weak();
    let app = app_state.clone();
    Arc::new(move || {
        let Some(ui) = ui_weak.upgrade() else { return };
        let st = lock_app(&app);
        let search = ui
            .global::<crate::StockStore>()
            .get_stock_search()
            .to_string();
        let cats = make_categories(&st.state, &search, st.config.date_year_first);
        ui.global::<crate::StockStore>().set_categories(cats);
        ui.set_cat_rows(make_cat_rows(&st.state));
        set_wishes(&ui, &st.state);
        ui.global::<crate::ConfigStore>()
            .set_cfg_tolerance_str(st.state.default_tolerance.value.to_string().into());
        ui.global::<crate::ConfigStore>()
            .set_cfg_tolerance_unit(st.state.default_tolerance.unit_index());
        ui.global::<crate::StockStore>()
            .set_stat_total(st.state.stock.len() as i32);
        ui.global::<crate::StockStore>()
            .set_stat_ok(st.state.stock.iter().filter(|i| i.qty >= i.obj).count() as i32);
        ui.global::<crate::StockStore>().set_stat_low(
            st.state
                .stock
                .iter()
                .filter(|i| i.qty > 0 && i.qty < i.obj)
                .count() as i32,
        );
        ui.global::<crate::StockStore>().set_stat_empty(
            st.state
                .stock
                .iter()
                .filter(|i| i.qty <= 0 && i.obj > 0)
                .count() as i32,
        );
        let desc = ui.global::<crate::StockStore>().get_stock_sort() == 2;
        ui.global::<crate::StockStore>().set_stock_dated(make_dated(
            &st.state,
            &search,
            desc,
            st.config.date_year_first,
        ));
    })
}

fn make_refresh_courses(ui: &AppWindow, app_state: &Arc<Mutex<App>>) -> RefreshFn {
    let ui_weak = ui.as_weak();
    let app = app_state.clone();
    Arc::new(move || {
        let Some(ui) = ui_weak.upgrade() else { return };
        let st = lock_app(&app);
        let search = ui
            .global::<crate::CoursesStore>()
            .get_course_search()
            .to_string();
        set_courses(&ui, &st, &search);
    })
}

fn set_courses(ui: &AppWindow, app: &App, search: &str) {
    let state = &app.state;
    let (cats, stock_total, stock_done, _) =
        make_course_cats(state, &app.config.active_profile, &app.bought, search);
    let (offstock, off_total, off_done) = make_offstock(state, search);
    let total = stock_total + off_total;
    ui.global::<crate::CoursesStore>().set_course_cats(cats);
    ui.global::<crate::CoursesStore>()
        .set_course_offstock(offstock);
    ui.global::<crate::CoursesStore>().set_course_total(total);
    ui.global::<crate::CoursesStore>()
        .set_course_done(stock_done + off_done);
    ui.global::<crate::CoursesStore>()
        .set_course_remaining(total - stock_done - off_done);
    ui.global::<crate::CoursesStore>()
        .set_courses_empty(total == 0);
}

fn make_refresh_meals(ui: &AppWindow, app_state: &Arc<Mutex<App>>) -> RefreshFn {
    let ui_weak = ui.as_weak();
    let app = app_state.clone();
    Arc::new(move || {
        let Some(ui) = ui_weak.upgrade() else { return };
        let st = lock_app(&app);
        ui.global::<crate::MenuStore>()
            .set_meals(make_meals(&st.state.meals));
    })
}

fn make_refresh_sync(ui: &AppWindow, app_state: &Arc<Mutex<App>>) -> RefreshFn {
    let ui_weak = ui.as_weak();
    let app = app_state.clone();
    Arc::new(move || {
        let Some(ui) = ui_weak.upgrade() else { return };
        let st = lock_app(&app);
        ui.set_sync_state(st.sync_state_int());
        ui.set_sync_label(st.sync_label());
        ui.global::<crate::ConfigStore>()
            .set_keystore_warning(keystore_warning());
        callbacks_conflicts::show(&ui, &st);
    })
}

fn keystore_warning() -> slint::SharedString {
    if secrets::Vault::system().insecure() {
        format!("⚠️ {}", t!("keystore_missing")).into()
    } else {
        Default::default()
    }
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
