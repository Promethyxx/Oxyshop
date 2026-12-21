//! Slint callbacks for configuration (WebDAV 1/2, backup, export/import of
//! data from the Config screen, language, application close).

use crate::DavRow;
use crate::language;
use crate::state::{App, lock_app};
use crate::storage::{
    DavAccount, DavConfig, MAX_EXTRA, backup_on_exit, clear_config, dav_test, import_json,
    save_config as save_cfg,
};
#[cfg(not(target_os = "android"))]
use crate::storage::{default_export_path, export_json_to};
use crate::{AppWindow, RefreshFn, ToastFn};
use slint::ComponentHandle;
use std::sync::{Arc, Mutex};

pub fn extra_model(config: &DavConfig) -> slint::ModelRc<DavRow> {
    let rows: Vec<DavRow> = config
        .extra
        .iter()
        .map(|a| DavRow {
            url: a.url.clone().into(),
            user: a.user.clone().into(),
            pass: a.pass.clone().into(),
        })
        .collect();
    slint::ModelRc::new(slint::VecModel::from(rows))
}

pub fn setup(
    ui: &AppWindow,
    app_state: &Arc<Mutex<App>>,
    rs: &RefreshFn,
    rc: &RefreshFn,
    rsync: &RefreshFn,
    toast: &ToastFn,
) {
    // ── Theme / language ─────────────────────────────────────────────────

    ui.on_set_language({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let rc = rc.clone();
        let rsync = rsync.clone();
        move |index| {
            let Some(ui) = ui_weak.upgrade() else { return };
            {
                let mut st = lock_app(&app);
                st.config.language = language::code(index).to_string();
                if let Err(e) = save_cfg(&st.config) {
                    eprintln!("Écriture config échouée : {e}");
                }
                language::apply(&ui, &st.config.language);
                #[cfg(any(target_os = "android", target_os = "windows"))]
                crate::notify::write_snapshot(&st);
            }
            ui.set_language_index(index);
            rs();
            rc();
            rsync();
        }
    });

    // ── Config WebDAV 1 ──────────────────────────────────────────────────

    ui.on_cfg_save({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rsync = rsync.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            {
                let mut st = lock_app(&app);
                st.config.url = ui.get_cfg_url().to_string();
                st.config.user = ui.get_cfg_user().to_string();
                st.config.pass = ui.get_cfg_pass().to_string();
                if let Err(e) = save_cfg(&st.config) {
                    eprintln!("Écriture config échouée : {e}");
                }
            }
            toast(&saved_message(&lock_app(&app).config));
            rsync();
        }
    });

    ui.on_cfg_test({
        let app = app_state.clone();
        let toast = toast.clone();
        let rsync = rsync.clone();
        let ui_weak = ui.as_weak();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            {
                let mut st = lock_app(&app);
                st.config.url = ui.get_cfg_url().to_string();
                st.config.user = ui.get_cfg_user().to_string();
                st.config.pass = ui.get_cfg_pass().to_string();
                if let Err(e) = save_cfg(&st.config) {
                    eprintln!("Écriture config échouée : {e}");
                }
            }
            let account = lock_app(&app).config.primary();
            if !account.is_complete() {
                toast(&format!("⚠️ {}", t!("fill_fields")));
                return;
            }
            let app2 = app.clone();
            let rsync2 = rsync.clone();
            let ui_weak2 = ui_weak.clone();
            std::thread::spawn(move || {
                let result = dav_test(&account);
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = ui_weak2.upgrade() else { return };
                    match result {
                        Ok(()) => {
                            lock_app(&app2).dav_ok = true;
                            rsync2();
                            ui.set_toast_msg(format!("✅ {}", t!("connection_ok")).into());
                            ui.set_toast_show(true);
                            let ui_w = ui_weak2.clone();
                            slint::Timer::single_shot(
                                std::time::Duration::from_millis(2000),
                                move || {
                                    if let Some(u) = ui_w.upgrade() {
                                        u.set_toast_show(false);
                                    }
                                },
                            );
                        }
                        Err(e) => {
                            ui.set_toast_msg(format!("⚠️ {}", e).into());
                            ui.set_toast_show(true);
                            let ui_w = ui_weak2.clone();
                            slint::Timer::single_shot(
                                std::time::Duration::from_millis(3000),
                                move || {
                                    if let Some(u) = ui_w.upgrade() {
                                        u.set_toast_show(false);
                                    }
                                },
                            );
                        }
                    }
                });
            });
        }
    });

    ui.on_cfg_clear({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rsync = rsync.clone();
        let toast = toast.clone();
        move || {
            if let Err(e) = clear_config() {
                eprintln!("Suppression config échouée : {e}");
            }
            {
                let mut st = lock_app(&app);
                let language = std::mem::take(&mut st.config.language);
                let dropbox_token = std::mem::take(&mut st.config.dropbox_token);
                let google_token = std::mem::take(&mut st.config.google_token);
                let onedrive_token = std::mem::take(&mut st.config.onedrive_token);
                let profiles = std::mem::take(&mut st.config.profiles);
                let active_profile = std::mem::take(&mut st.config.active_profile);
                st.config = DavConfig {
                    language,
                    dropbox_token,
                    google_token,
                    onedrive_token,
                    profiles,
                    active_profile,
                    ..DavConfig::default()
                };
                if let Err(e) = save_cfg(&st.config) {
                    eprintln!("Écriture config échouée : {e}");
                }
                st.dav_ok = st.dav_ok
                    && (st.config.has_dropbox()
                        || st.config.has_google()
                        || st.config.has_onedrive());
                #[cfg(any(target_os = "android", target_os = "windows"))]
                crate::notify::settings_changed(&st);
            }
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.set_cfg_url("".into());
            ui.set_cfg_user("".into());
            ui.set_cfg_pass("".into());
            ui.set_cfg_notify_enabled(true);
            ui.set_cfg_notify_days(DavConfig::default().notify_days);
            ui.set_cfg_notify_hour(DavConfig::default().notify_hour);
            toast(&format!("🗑️ {}", t!("config_cleared")));
            rsync();
        }
    });

    // ── Extra WebDAV accounts ────────────────────────────────────────────

    ui.on_extra_add({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = lock_app(&app);
            if st.config.extra.len() < MAX_EXTRA {
                st.config.extra.push(DavAccount::default());
            }
            ui.set_extras(extra_model(&st.config));
        }
    });

    ui.on_extra_edit({
        let app = app_state.clone();
        move |index, field, text| {
            let mut st = lock_app(&app);
            let Some(account) = st.config.extra.get_mut(index as usize) else {
                return;
            };
            match field {
                0 => account.url = text.to_string(),
                1 => account.user = text.to_string(),
                _ => account.pass = text.to_string(),
            }
        }
    });

    ui.on_extra_save({
        let app = app_state.clone();
        let rsync = rsync.clone();
        let toast = toast.clone();
        move || {
            {
                let st = lock_app(&app);
                if let Err(e) = save_cfg(&st.config) {
                    eprintln!("Écriture config échouée : {e}");
                }
            }
            toast(&saved_message(&lock_app(&app).config));
            rsync();
        }
    });

    ui.on_extra_test({
        let app = app_state.clone();
        let toast = toast.clone();
        move |index| {
            let account = lock_app(&app).config.extra.get(index as usize).cloned();
            let Some(account) = account.filter(DavAccount::is_complete) else {
                toast(&format!("⚠️ {}", t!("fill_fields")));
                return;
            };
            let toast = toast.clone();
            std::thread::spawn(move || {
                let result = dav_test(&account);
                let _ = slint::invoke_from_event_loop(move || match result {
                    Ok(()) => toast("✅ OK !"),
                    Err(e) => toast(&format!("⚠️ {e}")),
                });
            });
        }
    });

    ui.on_extra_remove({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rsync = rsync.clone();
        let toast = toast.clone();
        move |index| {
            let Some(ui) = ui_weak.upgrade() else { return };
            {
                let mut st = lock_app(&app);
                if (index as usize) < st.config.extra.len() {
                    st.config.extra.remove(index as usize);
                }
                if let Err(e) = save_cfg(&st.config) {
                    eprintln!("Écriture config échouée : {e}");
                }
                ui.set_extras(extra_model(&st.config));
            }
            toast(&format!("🗑️ {}", t!("config_cleared")));
            rsync();
        }
    });

    // ── Export / Import from the Config screen ──────────────────────────

    ui.on_cfg_export({
        let app = app_state.clone();
        let toast = toast.clone();
        move || {
            let st = lock_app(&app);

            #[cfg(not(target_os = "android"))]
            let result = {
                let default_path = default_export_path();
                let dialog = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .set_file_name(
                        default_path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "oxyshop.json".to_string()),
                    );
                let dialog = match default_path.parent() {
                    Some(dir) => dialog.set_directory(dir),
                    None => dialog,
                };
                match dialog.save_file() {
                    Some(path) => export_json_to(&path, &st.state),
                    None => return, // Cancelled by the user
                }
            };

            #[cfg(target_os = "android")]
            let result = crate::storage::export_json(&st.config, &st.state);

            match result {
                Ok(p) => toast(&format!(
                    "📤 {} : {}",
                    t!("exported"),
                    p.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| p.to_string_lossy().to_string())
                )),
                Err(e) => toast(&format!("⚠️ {}", e)),
            }
        }
    });

    ui.on_cfg_import({
        let app = app_state.clone();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move || {
            #[cfg(not(target_os = "android"))]
            {
                let file = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .pick_file();
                if let Some(path) = file {
                    let path_str = path.to_string_lossy().to_string();
                    match import_json(&path_str) {
                        Ok(new_state) => {
                            let count = new_state.stock.len();
                            {
                                let mut st = lock_app(&app);
                                st.state = new_state;
                                st.state.migrate();
                                st.save();
                            }
                            toast(&format!("📥 {}", t!("imported", count = count)));
                            rs();
                            rc();
                        }
                        Err(e) => toast(&format!("⚠️ {}", e)),
                    }
                }
            }
            #[cfg(target_os = "android")]
            {
                // On Android: try to import oxyshop-import.json from the app data directory.
                let data_dir = crate::storage::android_data_dir();
                let path = data_dir.join("oxyshop-import.json");
                let path_str = path.to_string_lossy().to_string();
                match import_json(&path_str) {
                    Ok(new_state) => {
                        let count = new_state.stock.len();
                        {
                            let mut st = lock_app(&app);
                            st.state = new_state;
                            st.state.migrate();
                            st.save();
                        }
                        toast(&format!("📥 {}", t!("imported", count = count)));
                        rs();
                        rc();
                    }
                    Err(_) => toast(&format!("📥 {}", t!("place_import_file"))),
                }
            }
        }
    });

    // ── Backup ────────────────────────────────────────────────────────────

    ui.on_cfg_set_backup_local({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |val| {
            {
                let mut st = lock_app(&app);
                st.config.backup_local = val;
                if let Err(e) = save_cfg(&st.config) {
                    eprintln!("Écriture config échouée : {e}");
                }
            }
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_cfg_backup_local(val);
            }
        }
    });

    ui.on_cfg_set_backup_webdav({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |val| {
            {
                let mut st = lock_app(&app);
                st.config.backup_webdav = val;
                if let Err(e) = save_cfg(&st.config) {
                    eprintln!("Écriture config échouée : {e}");
                }
            }
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_cfg_backup_webdav(val);
            }
        }
    });

    ui.on_cfg_set_data_dir({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let toast = toast.clone();
        move |path| {
            let (display, backup_display) = {
                let mut st = lock_app(&app);
                st.config.data_dir = path.to_string();
                if let Err(e) = save_cfg(&st.config) {
                    eprintln!("Écriture config échouée : {e}");
                }
                (st.config.data_dir_display(), st.config.backup_dir_display())
            };
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.set_cfg_data_dir_display(display.into());
            ui.set_cfg_backup_dir_display(backup_display.into());
            toast(&format!("📁 {}", t!("folder_saved")));
        }
    });

    ui.on_cfg_set_tab({
        let app = app_state.clone();
        move |idx, val| {
            let mut st = lock_app(&app);
            match idx {
                0 => st.config.tab_menu = val,
                1 => st.config.tab_stock = val,
                4 => st.config.tab_wishlist = val,
                _ => st.config.tab_courses = val,
            }
            if let Err(e) = save_cfg(&st.config) {
                eprintln!("Écriture config échouée : {e}");
            }
        }
    });

    ui.on_cfg_set_notify({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |val| {
            {
                let mut st = lock_app(&app);
                st.config.notify_enabled = val;
                if let Err(e) = save_cfg(&st.config) {
                    eprintln!("Écriture config échouée : {e}");
                }
                #[cfg(any(target_os = "android", target_os = "windows"))]
                crate::notify::settings_changed(&st);
            }
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_cfg_notify_enabled(val);
            }
        }
    });

    ui.on_cfg_step_notify({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |field, delta| {
            let (days, hour) = {
                let mut st = lock_app(&app);
                if field == 0 {
                    st.config.notify_days = (st.config.notify_days + delta).clamp(0, 60);
                } else {
                    st.config.notify_hour = (st.config.notify_hour + delta).rem_euclid(24);
                }
                if let Err(e) = save_cfg(&st.config) {
                    eprintln!("Écriture config échouée : {e}");
                }
                #[cfg(any(target_os = "android", target_os = "windows"))]
                crate::notify::settings_changed(&st);
                (st.config.notify_days, st.config.notify_hour)
            };
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_cfg_notify_days(days);
                ui.set_cfg_notify_hour(hour);
            }
        }
    });

    ui.on_cfg_test_notify({
        let app = app_state.clone();
        move || {
            let _st = lock_app(&app);
            #[cfg(any(target_os = "android", target_os = "windows"))]
            crate::notify::test(&_st);
        }
    });

    // ── Backup on exit ───────────────────────────────────────────────────

    ui.window().on_close_requested({
        let app = app_state.clone();
        #[cfg(not(target_os = "android"))]
        let ui_weak = ui.as_weak();
        move || {
            #[cfg(not(target_os = "android"))]
            if let Some(ui) = ui_weak.upgrade() {
                crate::window_state::save(ui.window());
            }
            let st = lock_app(&app);
            backup_on_exit(&st.config, &st.state);
            slint::CloseRequestResponse::HideWindow
        }
    });
}

fn saved_message(config: &DavConfig) -> String {
    if config.has_plain_http() {
        format!("⚠️ {}", t!("plain_http"))
    } else {
        format!("✅ {}", t!("config_saved"))
    }
}
