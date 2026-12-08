use crate::data;
use crate::nextcloud::{self, Credentials};
use crate::state::{lock_app, App};
use crate::storage::{backup_local_fn, make_client, save_config};
use crate::{AppWindow, RefreshFn, ToastFn};
use slint::ComponentHandle;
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
fn open_browser(url: &str) -> bool {
    webbrowser::open(url).is_ok()
}

#[cfg(target_os = "android")]
fn open_browser(url: &str) -> bool {
    crate::platform::get().is_some_and(|p| p.open_url(url))
}

fn wait_for_login(server: &str, folder: &str, attempt: u64) -> Result<Option<Connected>, String> {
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
        let remote = nextcloud::fetch(&client, &creds, &url)?;
        return Ok(Some(Connected { creds, url, remote }));
    }
    Err("timeout".to_string())
}

fn apply(ui: &AppWindow, app: &Arc<Mutex<App>>, connected: Connected, refresh: &Refresh) {
    let mut st = lock_app(app);
    st.config.url = connected.url;
    st.config.user = connected.creds.login_name;
    st.config.pass = connected.creds.app_password;
    if let Err(e) = save_config(&st.config) {
        eprintln!("Écriture config échouée : {e}");
    }
    let loaded = connected.remote.is_some();
    if let Some(mut remote) = connected.remote {
        backup_local_fn(&st.config, &st.state);
        if remote.meals.is_empty() {
            remote.meals = data::default_meals();
        }
        remote.migrate();
        st.state = remote;
    }
    st.dav_ok = true;
    st.save();
    let lang = st.lang_en;
    ui.set_cfg_url(st.config.url.clone().into());
    ui.set_cfg_user(st.config.user.clone().into());
    ui.set_cfg_pass(st.config.pass.clone().into());
    drop(st);
    for f in &refresh.all {
        f();
    }
    (refresh.toast)(match (loaded, lang) {
        (true, false) => "✅ Connecté, données du cloud chargées",
        (true, true) => "✅ Connected, cloud data loaded",
        (false, false) => "✅ Connecté, données envoyées",
        (false, true) => "✅ Connected, data uploaded",
    });
}

pub fn setup(
    ui: &AppWindow,
    app_state: &Arc<Mutex<App>>,
    refreshers: &[&RefreshFn],
    toast: &ToastFn,
) {
    let refresh = Refresh {
        all: refreshers.iter().map(|f| (*f).clone()).collect(),
        toast: toast.clone(),
    };

    let url = lock_app(app_state).config.url.clone();
    let (server, folder) = nextcloud::split_dav_url(&url)
        .unwrap_or_else(|| (String::new(), DEFAULT_FOLDER.to_string()));
    ui.set_nc_server(server.into());
    ui.set_nc_folder(folder.into());

    ui.on_nc_connect({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let attempt = ATTEMPT.fetch_add(1, Ordering::SeqCst) + 1;
            if ui.get_nc_waiting() {
                ui.set_nc_waiting(false);
                return;
            }
            let lang = lock_app(&app).lang_en;
            let Some(server) = nextcloud::normalize_server(&ui.get_nc_server()) else {
                (refresh.toast)(if lang { "⚠️ Invalid server address" } else { "⚠️ Adresse du serveur invalide" });
                return;
            };
            let folder = ui.get_nc_folder().trim().trim_matches('/').to_string();
            let folder = if folder.is_empty() { DEFAULT_FOLDER.to_string() } else { folder };
            ui.set_nc_server(server.clone().into());
            ui.set_nc_folder(folder.clone().into());
            ui.set_nc_waiting(true);

            let app = app.clone();
            let ui_weak = ui.as_weak();
            let refresh = refresh.clone();
            std::thread::spawn(move || {
                let result = wait_for_login(&server, &folder, attempt);
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = ui_weak.upgrade() else { return };
                    if ATTEMPT.load(Ordering::SeqCst) != attempt {
                        return;
                    }
                    ui.set_nc_waiting(false);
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
