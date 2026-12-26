use crate::callbacks_nextcloud::open_browser;
use crate::callbacks_profiles;
use crate::data;
use crate::oauth::{self, Provider};
use crate::profiles;
use crate::state::{App, lock_app};
use crate::storage::{
    DavConfig, backup_local_fn, dropbox_fetch, google_fetch, make_client, onedrive_fetch,
    save_config,
};
use crate::{AppWindow, RefreshFn, ToastFn, dropbox, google, onedrive};
use slint::ComponentHandle;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const GIVE_UP_AFTER: Duration = Duration::from_secs(10 * 60);

/// Only the latest attempt counts: starting or cancelling one retires the others.
static ATTEMPT: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Dropbox,
    Google,
    OneDrive,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Dropbox => "Dropbox",
            Kind::Google => "Google Drive",
            Kind::OneDrive => "OneDrive",
        }
    }

    fn provider(self) -> Provider {
        match self {
            Kind::Dropbox => dropbox::Api::default().provider,
            Kind::Google => google::Api::default().provider,
            Kind::OneDrive => onedrive::Api::default().provider,
        }
    }

    fn fetch(
        self,
        client: &reqwest::blocking::Client,
        token: &str,
        file: &str,
    ) -> Result<Option<data::AppState>, String> {
        match self {
            Kind::Dropbox => dropbox_fetch(client, token, file),
            Kind::Google => google_fetch(client, token, file),
            Kind::OneDrive => onedrive_fetch(client, token, file),
        }
    }

    fn token(self, config: &mut DavConfig) -> &mut String {
        match self {
            Kind::Dropbox => &mut config.dropbox_token,
            Kind::Google => &mut config.google_token,
            Kind::OneDrive => &mut config.onedrive_token,
        }
    }

    fn set_connected(self, ui: &AppWindow, value: bool) {
        match self {
            Kind::Dropbox => ui.set_dbx_connected(value),
            Kind::Google => ui.set_gdrive_connected(value),
            Kind::OneDrive => ui.set_onedrive_connected(value),
        }
    }

    fn set_waiting(self, ui: &AppWindow, value: bool) {
        match self {
            Kind::Dropbox => ui.set_dbx_waiting(value),
            Kind::Google => ui.set_gdrive_waiting(value),
            Kind::OneDrive => ui.set_onedrive_waiting(value),
        }
    }

    fn waiting(self, ui: &AppWindow) -> bool {
        match self {
            Kind::Dropbox => ui.get_dbx_waiting(),
            Kind::Google => ui.get_gdrive_waiting(),
            Kind::OneDrive => ui.get_onedrive_waiting(),
        }
    }
}

#[derive(Clone)]
struct Refresh {
    all: Vec<RefreshFn>,
    toast: ToastFn,
}

struct Connected {
    token: String,
    remote: Option<data::AppState>,
}

fn wait_for_login(kind: Kind, file: &str, attempt: u64) -> Result<Option<Connected>, String> {
    let client = make_client()?;
    let provider = kind.provider();
    let login = oauth::start(&provider)?;
    if !open_browser(&login.url) {
        return Err("browser".to_string());
    }
    let cancelled = || ATTEMPT.load(Ordering::SeqCst) != attempt;
    let Some(code) = login.wait(GIVE_UP_AFTER, cancelled)? else {
        return Ok(None);
    };
    let token = login.finish(&provider, &client, &code)?;
    let remote = kind.fetch(&client, &token, file)?;
    Ok(Some(Connected { token, remote }))
}

fn apply(
    kind: Kind,
    ui: &AppWindow,
    app: &Arc<Mutex<App>>,
    connected: Connected,
    refresh: &Refresh,
) {
    let mut st = lock_app(app);
    // With WebDAV already in use, the data on screen is the reference.
    let remote = connected.remote.filter(|_| !st.config.has_webdav());
    *kind.token(&mut st.config) = connected.token;
    if let Err(e) = save_config(&st.config) {
        eprintln!("Écriture config échouée : {e}");
    }
    let loaded = remote.is_some();
    if let Some(mut remote) = remote {
        backup_local_fn(&st.config, &st.state);
        remote.migrate();
        st.state = remote;
    }
    st.dav_ok = true;
    st.session_states.clear();
    st.save();
    drop(st);
    kind.set_connected(ui, true);
    for f in &refresh.all {
        f();
    }
    let message = if loaded {
        t!("connected_loaded")
    } else {
        t!("connected_uploaded")
    };
    (refresh.toast)(&format!("✅ {message}"));
    callbacks_profiles::resync(ui, app, &refresh.all);
}

fn setup_kind(kind: Kind, ui: &AppWindow, app_state: &Arc<Mutex<App>>, refresh: &Refresh) {
    let connect = {
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let refresh = refresh.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let attempt = ATTEMPT.fetch_add(1, Ordering::SeqCst) + 1;
            if kind.waiting(&ui) {
                kind.set_waiting(&ui, false);
                return;
            }
            kind.set_waiting(&ui, true);

            let app = app.clone();
            let ui_weak = ui.as_weak();
            let refresh = refresh.clone();
            let file = profiles::data_file(&lock_app(&app).config.active_profile);
            std::thread::spawn(move || {
                let result = wait_for_login(kind, &file, attempt);
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = ui_weak.upgrade() else { return };
                    if ATTEMPT.load(Ordering::SeqCst) != attempt {
                        return;
                    }
                    kind.set_waiting(&ui, false);
                    match result {
                        Ok(Some(connected)) => apply(kind, &ui, &app, connected, &refresh),
                        Ok(None) => {}
                        Err(e) => (refresh.toast)(&format!("⚠️ {} : {e}", kind.name())),
                    }
                });
            });
        }
    };

    let disconnect = {
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let refresh = refresh.clone();
        move || {
            {
                let mut st = lock_app(&app);
                kind.token(&mut st.config).clear();
                st.conflicts.clear();
                if let Err(e) = save_config(&st.config) {
                    eprintln!("Écriture config échouée : {e}");
                }
                st.dav_ok = st.dav_ok
                    && (st.config.has_webdav()
                        || st.config.has_dropbox()
                        || st.config.has_google()
                        || st.config.has_onedrive());
            }
            let Some(ui) = ui_weak.upgrade() else { return };
            kind.set_connected(&ui, false);
            for f in &refresh.all {
                f();
            }
        }
    };

    match kind {
        Kind::Dropbox => {
            ui.on_dbx_connect(connect);
            ui.on_dbx_disconnect(disconnect);
        }
        Kind::Google => {
            ui.on_gdrive_connect(connect);
            ui.on_gdrive_disconnect(disconnect);
        }
        Kind::OneDrive => {
            ui.on_onedrive_connect(connect);
            ui.on_onedrive_disconnect(disconnect);
        }
    }
}

/// A login started for one profile must not end up in another one.
pub fn cancel(ui: &AppWindow) {
    ATTEMPT.fetch_add(1, Ordering::SeqCst);
    ui.set_dbx_waiting(false);
    ui.set_gdrive_waiting(false);
    ui.set_onedrive_waiting(false);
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

    let (dropbox, google, onedrive, generic) = {
        let st = lock_app(app_state);
        (
            st.config.has_dropbox(),
            st.config.has_google(),
            st.config.has_onedrive(),
            st.config.has_webdav() && !st.config.url.contains("/remote.php/dav"),
        )
    };
    ui.set_dbx_connected(dropbox);
    ui.set_gdrive_connected(google);
    ui.set_onedrive_connected(onedrive);
    ui.set_cloud_provider(if dropbox {
        1
    } else if google {
        2
    } else if onedrive {
        3
    } else if generic {
        4
    } else {
        0
    });

    setup_kind(Kind::Dropbox, ui, app_state, &refresh);
    setup_kind(Kind::Google, ui, app_state, &refresh);
    setup_kind(Kind::OneDrive, ui, app_state, &refresh);
}
