use crate::app::state::{App, lock_app};
use crate::app::views::Views;
use crate::domain::data;
use crate::domain::profiles;
use crate::storage::{DavAccount, backup_local_fn, make_client, prepare_folder};
use crate::sync::nextcloud::{self, Credentials};
use crate::{AppWindow, RefreshFn, RemotePath, ToastFn};
use slint::{ComponentHandle, SharedString};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const DEFAULT_FOLDER: &str = "Oxyshop";
const POLL_EVERY: Duration = Duration::from_secs(2);
const GIVE_UP_AFTER: Duration = Duration::from_secs(20 * 60);

/// Only the latest attempt counts: starting or cancelling one retires the others.
static ATTEMPT: AtomicU64 = AtomicU64::new(0);

#[derive(Clone)]
struct Refresh {
    all: Vec<RefreshFn>,
    toast: ToastFn,
}

struct Connected {
    creds: Credentials,
    url: String,
    remote: Option<data::AppState>,
}

#[cfg(not(target_os = "android"))]
pub(crate) fn open_browser(url: &str) -> bool {
    webbrowser::open(url).is_ok()
}

#[cfg(target_os = "android")]
pub(crate) fn open_browser(url: &str) -> bool {
    crate::platform::get().is_some_and(|p| p.open_url(url))
}

/// Where an account keeps the data, as shown in the settings.
fn shown_path(url: &str) -> String {
    if url.trim().is_empty() {
        return String::new();
    }
    let folder = DavAccount {
        url: url.trim().to_string(),
        ..DavAccount::default()
    }
    .folder_url();
    let path = nextcloud::split_dav_url(&folder).map_or(folder, |(_, path)| path);
    path.trim_end_matches('/').to_string()
}

fn wait_for_login(
    server: &str,
    folder: &str,
    file: &str,
    attempt: u64,
) -> Result<Option<Connected>, String> {
    let client = make_client()?;
    let login = nextcloud::start(&client, server)?;
    if !open_browser(&login.login) {
        return Err("browser".to_string());
    }
    let started = Instant::now();
    while started.elapsed() < GIVE_UP_AFTER {
        std::thread::sleep(POLL_EVERY);
        if ATTEMPT.load(Ordering::SeqCst) != attempt {
            return Ok(None);
        }
        // The network can drop while the app is in the background: keep trying.
        let Ok(Some(creds)) = nextcloud::poll(&client, &login.poll) else {
            continue;
        };
        nextcloud::ensure_folder(&client, &creds, folder)?;
        let url = nextcloud::folder_url(&creds.server, &creds.login_name, folder)
            .ok_or("invalid address")?;
        let account = DavAccount {
            url: url.clone(),
            user: creds.login_name.clone(),
            pass: creds.app_password.clone(),
        };
        prepare_folder(&client, &account)?;
        let remote = nextcloud::fetch(&client, &creds, &account.folder_url(), file)?;
        return Ok(Some(Connected { creds, url, remote }));
    }
    Err("timeout".to_string())
}

fn apply(ui: &AppWindow, app: &Arc<Mutex<App>>, connected: Connected, refresh: &Refresh) {
    let mut st = lock_app(app);
    st.config.servers.url = connected.url;
    st.config.servers.user = connected.creds.login_name;
    st.config.servers.pass = connected.creds.app_password;
    crate::warn::save_settings(&st.config);
    let loaded = connected.remote.is_some();
    if let Some(mut remote) = connected.remote {
        backup_local_fn(&st.config, &st.state);
        remote.migrate();
        st.state = remote;
    }
    st.dav_ok = true;
    st.session_states.clear();
    st.save();
    ui.global::<crate::ConfigStore>()
        .set_cfg_url(st.config.servers.url.clone().into());
    ui.global::<crate::ConfigStore>()
        .set_cfg_user(st.config.servers.user.clone().into());
    ui.global::<crate::ConfigStore>()
        .set_cfg_pass(st.config.servers.pass.clone().into());
    drop(st);
    for f in &refresh.all {
        f();
    }
    let message = if loaded {
        t!("connected_loaded")
    } else {
        t!("connected_uploaded")
    };
    (refresh.toast)(&format!("✅ {message}"));
    crate::app::profiles::resync(ui, app, &refresh.all);
}

/// A login started for one profile must not end up in another one.
pub fn cancel(ui: &AppWindow) {
    ATTEMPT.fetch_add(1, Ordering::SeqCst);
    ui.global::<crate::ConfigStore>().set_nc_waiting(false);
}

pub fn setup(ui: &AppWindow, app_state: &Arc<Mutex<App>>, views: &Views, toast: &ToastFn) {
    let refresh = Refresh {
        all: views.all().to_vec(),
        toast: toast.clone(),
    };

    let url = lock_app(app_state).config.servers.url.clone();
    let (server, folder) = nextcloud::split_dav_url(&url)
        .unwrap_or_else(|| (String::new(), DEFAULT_FOLDER.to_string()));
    ui.global::<crate::ConfigStore>()
        .set_nc_server(server.into());
    ui.global::<crate::ConfigStore>()
        .set_nc_folder(folder.into());

    let paths = ui.global::<RemotePath>();
    paths.on_of_url(|url| shown_path(&url).into());
    paths.on_of_folder(|folder| {
        nextcloud::folder_url("https://x", "x", &folder)
            .map_or_else(SharedString::new, |url| shown_path(&url).into())
    });

    ui.global::<crate::ConfigStore>().on_nc_connect({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let attempt = ATTEMPT.fetch_add(1, Ordering::SeqCst) + 1;
            if ui.global::<crate::ConfigStore>().get_nc_waiting() {
                ui.global::<crate::ConfigStore>().set_nc_waiting(false);
                return;
            }
            let Some(server) =
                nextcloud::normalize_server(&ui.global::<crate::ConfigStore>().get_nc_server())
            else {
                let message = if ui
                    .global::<crate::ConfigStore>()
                    .get_nc_server()
                    .trim()
                    .to_ascii_lowercase()
                    .starts_with("http://")
                {
                    t!("plain_http")
                } else {
                    t!("invalid_server")
                };
                (refresh.toast)(&format!("⚠️ {message}"));
                return;
            };
            let folder = ui
                .global::<crate::ConfigStore>()
                .get_nc_folder()
                .trim()
                .trim_matches('/')
                .to_string();
            let folder = if folder.is_empty() {
                DEFAULT_FOLDER.to_string()
            } else {
                folder
            };
            ui.global::<crate::ConfigStore>()
                .set_nc_server(server.clone().into());
            ui.global::<crate::ConfigStore>()
                .set_nc_folder(folder.clone().into());
            ui.global::<crate::ConfigStore>().set_nc_waiting(true);

            let app = app.clone();
            let ui_weak = ui.as_weak();
            let refresh = refresh.clone();
            let file = profiles::data_file(&lock_app(&app).config.active_profile);
            std::thread::spawn(move || {
                let result = wait_for_login(&server, &folder, &file, attempt);
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = ui_weak.upgrade() else { return };
                    if ATTEMPT.load(Ordering::SeqCst) != attempt {
                        return;
                    }
                    ui.global::<crate::ConfigStore>().set_nc_waiting(false);
                    match result {
                        Ok(Some(connected)) => apply(&ui, &app, connected, &refresh),
                        Ok(None) => {}
                        Err(e) => (refresh.toast)(&format!("⚠️ Nextcloud : {e}")),
                    }
                });
            });
        }
    });
}
