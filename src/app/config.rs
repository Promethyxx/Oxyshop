//! Slint callbacks for configuration (WebDAV 1/2, backup, export/import of
//! data from the Config screen, language, application close).

use crate::DavRow;
use crate::app::state::{App, lock_app};
use crate::app::views::Views;
use crate::language;
use crate::sheets::{self, SheetFormat};
#[cfg(not(target_os = "android"))]
use crate::storage::default_export_path;
use crate::storage::{
    Config, DavAccount, MAX_EXTRA, Prefs, backup_local_fn, backup_on_exit, clear_config, dav_test,
    export_json_to, import_json,
};
use crate::sync::cloud::Cloud;
use crate::{AppWindow, ToastFn};
use slint::ComponentHandle;
use std::sync::{Arc, Mutex};

pub fn extra_model(config: &Config) -> slint::ModelRc<DavRow> {
    let rows: Vec<DavRow> = config
        .servers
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

pub fn setup(ui: &AppWindow, app_state: &Arc<Mutex<App>>, views: &Views, toast: &ToastFn) {
    let rs = &views.stock;
    let rc = &views.courses;
    let rm = &views.meals;
    let rsync = &views.sync;
    // ── Theme / language ─────────────────────────────────────────────────

    ui.global::<crate::ConfigStore>().on_set_language({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let rc = rc.clone();
        let rsync = rsync.clone();
        move |index| {
            let Some(ui) = ui_weak.upgrade() else { return };
            {
                let mut st = lock_app(&app);
                st.config.prefs.language = language::code(index).to_string();
                crate::warn::save_settings(&st.config);
                language::apply(&ui, &st.config.prefs.language);
                #[cfg(any(target_os = "android", target_os = "windows"))]
                crate::notify::write_snapshot(&st);
            }
            ui.global::<crate::ConfigStore>().set_language_index(index);
            rs();
            rc();
            rsync();
        }
    });

    // ── Config WebDAV 1 ──────────────────────────────────────────────────

    ui.global::<crate::ConfigStore>().on_cfg_save({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rsync = rsync.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            {
                let mut st = lock_app(&app);
                st.config.servers.url = ui.global::<crate::ConfigStore>().get_cfg_url().to_string();
                st.config.servers.user =
                    ui.global::<crate::ConfigStore>().get_cfg_user().to_string();
                st.config.servers.pass =
                    ui.global::<crate::ConfigStore>().get_cfg_pass().to_string();
                crate::warn::save_settings(&st.config);
            }
            toast(&saved_message(&lock_app(&app).config));
            rsync();
        }
    });

    ui.global::<crate::ConfigStore>().on_cfg_test({
        let app = app_state.clone();
        let toast = toast.clone();
        let rsync = rsync.clone();
        let ui_weak = ui.as_weak();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            {
                let mut st = lock_app(&app);
                st.config.servers.url = ui.global::<crate::ConfigStore>().get_cfg_url().to_string();
                st.config.servers.user =
                    ui.global::<crate::ConfigStore>().get_cfg_user().to_string();
                st.config.servers.pass =
                    ui.global::<crate::ConfigStore>().get_cfg_pass().to_string();
                crate::warn::save_settings(&st.config);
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

    ui.global::<crate::ConfigStore>().on_cfg_clear({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rsync = rsync.clone();
        let toast = toast.clone();
        move || {
            if let Err(e) = clear_config() {
                eprintln!("config: {e}");
                crate::warn::user(format!("⚠️ {}", t!("save_failed", error = e.to_string())));
            }
            {
                let mut st = lock_app(&app);
                st.conflicts.clear();
                let language = std::mem::take(&mut st.config.prefs.language);
                let tokens =
                    Cloud::ALL.map(|cloud| std::mem::take(cloud.token_mut(&mut st.config)));
                let profiles = std::mem::take(&mut st.config.profiles);
                let active_profile = std::mem::take(&mut st.config.active_profile);
                st.config = Config {
                    prefs: Prefs {
                        language,
                        ..Prefs::default()
                    },
                    profiles,
                    active_profile,
                    ..Config::default()
                };
                for (cloud, token) in Cloud::ALL.into_iter().zip(tokens) {
                    *cloud.token_mut(&mut st.config) = token;
                }
                crate::warn::save_settings(&st.config);
                st.dav_ok = st.dav_ok && st.config.has_cloud();
                #[cfg(any(target_os = "android", target_os = "windows"))]
                crate::notify::settings_changed(&st);
            }
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.global::<crate::ConfigStore>().set_cfg_url("".into());
            ui.global::<crate::ConfigStore>().set_cfg_user("".into());
            ui.global::<crate::ConfigStore>().set_cfg_pass("".into());
            ui.global::<crate::ConfigStore>()
                .set_cfg_notify_enabled(true);
            ui.global::<crate::ConfigStore>()
                .set_cfg_notify_days(Config::default().prefs.notify_days);
            ui.global::<crate::ConfigStore>()
                .set_cfg_notify_hour(Config::default().prefs.notify_hour);
            toast(&format!("🗑️ {}", t!("config_cleared")));
            rsync();
        }
    });

    // ── Extra WebDAV accounts ────────────────────────────────────────────

    ui.global::<crate::ConfigStore>().on_extra_add({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = lock_app(&app);
            if st.config.servers.extra.len() < MAX_EXTRA {
                st.config.servers.extra.push(DavAccount::default());
            }
            ui.global::<crate::ConfigStore>()
                .set_extras(extra_model(&st.config));
        }
    });

    ui.global::<crate::ConfigStore>().on_extra_edit({
        let app = app_state.clone();
        move |index, field, text| {
            let mut st = lock_app(&app);
            let Some(account) = st.config.servers.extra.get_mut(index as usize) else {
                return;
            };
            match field {
                0 => account.url = text.to_string(),
                1 => account.user = text.to_string(),
                _ => account.pass = text.to_string(),
            }
        }
    });

    ui.global::<crate::ConfigStore>().on_extra_save({
        let app = app_state.clone();
        let rsync = rsync.clone();
        let toast = toast.clone();
        move || {
            {
                let st = lock_app(&app);
                crate::warn::save_settings(&st.config);
            }
            toast(&saved_message(&lock_app(&app).config));
            rsync();
        }
    });

    ui.global::<crate::ConfigStore>().on_extra_test({
        let app = app_state.clone();
        let toast = toast.clone();
        move |index| {
            let account = lock_app(&app)
                .config
                .servers
                .extra
                .get(index as usize)
                .cloned();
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

    ui.global::<crate::ConfigStore>().on_extra_remove({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rsync = rsync.clone();
        let toast = toast.clone();
        move |index| {
            let Some(ui) = ui_weak.upgrade() else { return };
            {
                let mut st = lock_app(&app);
                if (index as usize) < st.config.servers.extra.len() {
                    st.config.servers.extra.remove(index as usize);
                }
                crate::warn::save_settings(&st.config);
                ui.global::<crate::ConfigStore>()
                    .set_extras(extra_model(&st.config));
            }
            toast(&format!("🗑️ {}", t!("config_cleared")));
            rsync();
        }
    });

    // ── Export / Import from the Config screen ──────────────────────────

    ui.global::<crate::ConfigStore>().on_cfg_export({
        let app = app_state.clone();
        let toast = toast.clone();
        move |format| {
            let sheet = sheet_format(format);
            let extension = sheet.map_or("json", SheetFormat::extension);

            #[cfg(not(target_os = "android"))]
            let path = {
                let default_path = default_export_path().with_extension(extension);
                let dialog = rfd::FileDialog::new()
                    .add_filter(extension.to_uppercase(), &[extension])
                    .set_file_name(format!("oxyshop.{extension}"));
                let dialog = match default_path.parent() {
                    Some(dir) => dialog.set_directory(dir),
                    None => dialog,
                };
                match dialog.save_file() {
                    Some(path) => path,
                    None => return, // Cancelled by the user
                }
            };

            #[cfg(target_os = "android")]
            let path = crate::storage::android_data_dir().join(format!("oxyshop.{extension}"));

            let st = lock_app(&app);
            let result = match sheet {
                Some(format) => sheets::export(&path, &st.state, format),
                None => export_json_to(&path, &st.state).map(drop),
            };
            drop(st);

            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.to_string_lossy().to_string());
            #[cfg(target_os = "android")]
            let (result, name) = (
                result.and_then(|()| publish(&path, sheet)),
                format!("{}/{name}", crate::downloads::FOLDER),
            );

            match result {
                Ok(()) => toast(&format!("📤 {} : {name}", t!("exported"))),
                Err(e) => toast(&format!("⚠️ {}", e)),
            }
        }
    });

    ui.on_cfg_import({
        let app = app_state.clone();
        let rs = rs.clone();
        let rc = rc.clone();
        let rm = rm.clone();
        let toast = toast.clone();
        #[cfg(target_os = "android")]
        let waiting = std::cell::RefCell::new(None);
        move |format| {
            let sheet = sheet_format(format);
            let extension = sheet.map_or("json", SheetFormat::extension);
            let finish = {
                let (app, toast) = (app.clone(), toast.clone());
                let (rs, rc, rm) = (rs.clone(), rc.clone(), rm.clone());
                move |path: &std::path::Path| match import_file(&app, path, sheet) {
                    Ok(count) => {
                        toast(&format!("📥 {}", t!("imported", count = count)));
                        rs();
                        rc();
                        rm();
                    }
                    Err(e) => toast(&format!("⚠️ {}", e)),
                }
            };

            #[cfg(not(target_os = "android"))]
            if let Some(path) = rfd::FileDialog::new()
                .add_filter(extension.to_uppercase(), &[extension])
                .pick_file()
            {
                finish(&path);
            }

            #[cfg(target_os = "android")]
            {
                let path =
                    crate::storage::android_data_dir().join(format!("oxyshop-import.{extension}"));
                let toast = toast.clone();
                let timer = crate::import_picker::pick(path, move |picked| match picked {
                    Ok(path) => finish(path),
                    Err(()) => toast(&format!("⚠️ {}", t!("import_failed"))),
                });
                *waiting.borrow_mut() = timer;
            }
        }
    });

    // ── Backup ────────────────────────────────────────────────────────────

    ui.global::<crate::ConfigStore>().on_cfg_set_backup_local({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |val| {
            {
                let mut st = lock_app(&app);
                st.config.prefs.backup_local = val;
                crate::warn::save_settings(&st.config);
            }
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<crate::ConfigStore>().set_cfg_backup_local(val);
            }
        }
    });

    ui.global::<crate::ConfigStore>().on_cfg_set_backup_webdav({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |val| {
            {
                let mut st = lock_app(&app);
                st.config.prefs.backup_webdav = val;
                crate::warn::save_settings(&st.config);
            }
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<crate::ConfigStore>().set_cfg_backup_webdav(val);
            }
        }
    });

    ui.global::<crate::ConfigStore>().on_cfg_set_data_dir({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let toast = toast.clone();
        move |path| {
            let (display, backup_display) = {
                let mut st = lock_app(&app);
                st.config.data_dir = path.to_string();
                crate::warn::save_settings(&st.config);
                (st.config.data_dir_display(), st.config.backup_dir_display())
            };
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.global::<crate::ConfigStore>()
                .set_cfg_data_dir_display(display.into());
            ui.global::<crate::ConfigStore>()
                .set_cfg_backup_dir_display(backup_display.into());
            toast(&format!("📁 {}", t!("folder_saved")));
        }
    });

    ui.global::<crate::ConfigStore>().on_cfg_set_tab({
        let app = app_state.clone();
        move |idx, val| {
            let mut st = lock_app(&app);
            match idx {
                0 => st.config.prefs.tab_menu = val,
                1 => st.config.prefs.tab_stock = val,
                4 => st.config.prefs.tab_wishlist = val,
                _ => st.config.prefs.tab_courses = val,
            }
            crate::warn::save_settings(&st.config);
        }
    });

    ui.global::<crate::ConfigStore>().on_cfg_set_notify({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |val| {
            {
                let mut st = lock_app(&app);
                st.config.prefs.notify_enabled = val;
                crate::warn::save_settings(&st.config);
                #[cfg(any(target_os = "android", target_os = "windows"))]
                crate::notify::settings_changed(&st);
            }
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<crate::ConfigStore>()
                    .set_cfg_notify_enabled(val);
            }
        }
    });

    ui.global::<crate::ConfigStore>().on_cfg_step_notify({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |field, delta| {
            let (days, hour) = {
                let mut st = lock_app(&app);
                if field == 0 {
                    st.config.prefs.notify_days =
                        (st.config.prefs.notify_days + delta).clamp(0, 60);
                } else {
                    st.config.prefs.notify_hour =
                        (st.config.prefs.notify_hour + delta).rem_euclid(24);
                }
                crate::warn::save_settings(&st.config);
                #[cfg(any(target_os = "android", target_os = "windows"))]
                crate::notify::settings_changed(&st);
                (st.config.prefs.notify_days, st.config.prefs.notify_hour)
            };
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<crate::ConfigStore>().set_cfg_notify_days(days);
                ui.global::<crate::ConfigStore>().set_cfg_notify_hour(hour);
            }
        }
    });

    ui.global::<crate::ConfigStore>().on_cfg_test_notify({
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
        let ui_weak = ui.as_weak();
        let closing = std::cell::Cell::new(false);
        move || {
            #[cfg(not(target_os = "android"))]
            if let Some(ui) = ui_weak.upgrade() {
                crate::window_state::save(ui.window());
            }
            let st = lock_app(&app);
            if !st.config.sync_configured() {
                backup_on_exit(&st.config, &st.state);
                return slint::CloseRequestResponse::HideWindow;
            }
            // Closing a second time does not wait for the server
            if closing.replace(true) {
                return slint::CloseRequestResponse::HideWindow;
            }
            let (uploads, config, state) =
                (st.uploads.clone(), st.config.clone(), st.state.clone());
            let ui_weak = ui_weak.clone();
            std::thread::spawn(move || {
                uploads.flush();
                backup_on_exit(&config, &state);
                let _ = ui_weak.upgrade_in_event_loop(|ui| {
                    if let Err(e) = ui.hide() {
                        eprintln!("close: {e}");
                    }
                });
            });
            slint::CloseRequestResponse::KeepWindowShown
        }
    });
}

fn saved_message(config: &Config) -> String {
    if config.has_plain_http() {
        format!("⚠️ {}", t!("plain_http"))
    } else {
        format!("✅ {}", t!("config_saved"))
    }
}

fn sheet_format(index: i32) -> Option<SheetFormat> {
    match index {
        1 => Some(SheetFormat::Csv),
        2 => Some(SheetFormat::Xlsx),
        _ => None,
    }
}

/// Moves an export from the private folder, out of reach, to the public one.
#[cfg(target_os = "android")]
fn publish(path: &std::path::Path, sheet: Option<SheetFormat>) -> Result<(), String> {
    let mime = match sheet {
        None => "application/json",
        Some(SheetFormat::Csv) => "text/csv",
        Some(SheetFormat::Xlsx) => {
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        }
    };
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("oxyshop");
    let saved = crate::downloads::save(name, mime, &bytes);
    if let Err(e) = std::fs::remove_file(path) {
        eprintln!("export: {e}");
    }
    saved
        .then_some(())
        .ok_or_else(|| crate::downloads::FOLDER.to_string())
}

/// JSON replaces all the data, CSV and xlsx only the lists they contain.
pub fn import_file(
    app: &Arc<Mutex<App>>,
    path: &std::path::Path,
    sheet: Option<SheetFormat>,
) -> Result<usize, String> {
    let json = match sheet {
        Some(_) => None,
        None => Some(import_json(&path.to_string_lossy())?),
    };
    let mut st = lock_app(app);
    backup_local_fn(&st.config, &st.state);
    let count = match (sheet, json) {
        (Some(format), _) => sheets::import(path, &mut st.state, format)?,
        (None, Some(mut new_state)) => {
            new_state.migrate();
            let count = new_state.stock.len();
            st.state = new_state;
            count
        }
        (None, None) => return Ok(0),
    };
    st.save();
    Ok(count)
}
