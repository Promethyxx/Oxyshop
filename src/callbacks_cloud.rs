use crate::callbacks_nextcloud::open_browser;
use crate::callbacks_profiles;
use crate::cloud::Cloud;
use crate::data;
use crate::oauth;
use crate::profiles;
use crate::state::{App, lock_app};
use crate::storage::{backup_local_fn, cloud_fetch, forget_references, make_client};
use crate::{AppWindow, RefreshFn, ToastFn};
use slint::ComponentHandle;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const GIVE_UP_AFTER: Duration = Duration::from_secs(10 * 60);

/// Only the latest attempt counts: starting or cancelling one retires the others.
static ATTEMPT: AtomicU64 = AtomicU64::new(0);

fn set_connected(cloud: Cloud, ui: &AppWindow, value: bool) {
    match cloud {
        Cloud::Dropbox => ui.global::<crate::ConfigStore>().set_dbx_connected(value),
        Cloud::Google => ui
            .global::<crate::ConfigStore>()
            .set_gdrive_connected(value),
        Cloud::OneDrive => ui
            .global::<crate::ConfigStore>()
            .set_onedrive_connected(value),
    }
}

fn set_waiting(cloud: Cloud, ui: &AppWindow, value: bool) {
    match cloud {
        Cloud::Dropbox => ui.global::<crate::ConfigStore>().set_dbx_waiting(value),
        Cloud::Google => ui.global::<crate::ConfigStore>().set_gdrive_waiting(value),
        Cloud::OneDrive => ui
            .global::<crate::ConfigStore>()
            .set_onedrive_waiting(value),
    }
}

fn waiting(cloud: Cloud, ui: &AppWindow) -> bool {
    match cloud {
        Cloud::Dropbox => ui.global::<crate::ConfigStore>().get_dbx_waiting(),
        Cloud::Google => ui.global::<crate::ConfigStore>().get_gdrive_waiting(),
        Cloud::OneDrive => ui.global::<crate::ConfigStore>().get_onedrive_waiting(),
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

fn wait_for_login(cloud: Cloud, file: &str, attempt: u64) -> Result<Option<Connected>, String> {
    let client = make_client()?;
    let provider = cloud.provider();
    let login = oauth::start(&provider)?;
    if !open_browser(&login.url) {
        return Err("browser".to_string());
    }
    let cancelled = || ATTEMPT.load(Ordering::SeqCst) != attempt;
    let Some(code) = login.wait(GIVE_UP_AFTER, cancelled)? else {
        return Ok(None);
    };
    let token = login.finish(&provider, &client, &code)?;
    let remote = cloud_fetch(cloud, &client, &token, file)?;
    Ok(Some(Connected { token, remote }))
}

fn apply(
    cloud: Cloud,
    ui: &AppWindow,
    app: &Arc<Mutex<App>>,
    connected: Connected,
    refresh: &Refresh,
) {
    let mut st = lock_app(app);
    // With WebDAV already in use, the data on screen is the reference.
    let remote = connected.remote.filter(|_| !st.config.has_webdav());
    forget_references(&st.config, cloud);
    *cloud.token_mut(&mut st.config) = connected.token;
    crate::warn::save_settings(&st.config);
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
    set_connected(cloud, ui, true);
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

fn setup_cloud(cloud: Cloud, ui: &AppWindow, app_state: &Arc<Mutex<App>>, refresh: &Refresh) {
    let connect = {
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let refresh = refresh.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let attempt = ATTEMPT.fetch_add(1, Ordering::SeqCst) + 1;
            if waiting(cloud, &ui) {
                set_waiting(cloud, &ui, false);
                return;
            }
            set_waiting(cloud, &ui, true);

            let app = app.clone();
            let ui_weak = ui.as_weak();
            let refresh = refresh.clone();
            let file = profiles::data_file(&lock_app(&app).config.active_profile);
            std::thread::spawn(move || {
                let result = wait_for_login(cloud, &file, attempt);
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = ui_weak.upgrade() else { return };
                    if ATTEMPT.load(Ordering::SeqCst) != attempt {
                        return;
                    }
                    set_waiting(cloud, &ui, false);
                    match result {
                        Ok(Some(connected)) => apply(cloud, &ui, &app, connected, &refresh),
                        Ok(None) => {}
                        Err(e) => (refresh.toast)(&format!("⚠️ {} : {e}", cloud.name())),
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
                forget_references(&st.config, cloud);
                cloud.token_mut(&mut st.config).clear();
                st.conflicts.clear();
                crate::warn::save_settings(&st.config);
                st.dav_ok = st.dav_ok && (st.config.has_webdav() || st.config.has_cloud());
            }
            let Some(ui) = ui_weak.upgrade() else { return };
            set_connected(cloud, &ui, false);
            for f in &refresh.all {
                f();
            }
        }
    };

    match cloud {
        Cloud::Dropbox => {
            ui.global::<crate::ConfigStore>().on_dbx_connect(connect);
            ui.global::<crate::ConfigStore>()
                .on_dbx_disconnect(disconnect);
        }
        Cloud::Google => {
            ui.global::<crate::ConfigStore>().on_gdrive_connect(connect);
            ui.global::<crate::ConfigStore>()
                .on_gdrive_disconnect(disconnect);
        }
        Cloud::OneDrive => {
            ui.global::<crate::ConfigStore>()
                .on_onedrive_connect(connect);
            ui.global::<crate::ConfigStore>()
                .on_onedrive_disconnect(disconnect);
        }
    }
}

/// A login started for one profile must not end up in another one.
pub fn cancel(ui: &AppWindow) {
    ATTEMPT.fetch_add(1, Ordering::SeqCst);
    ui.global::<crate::ConfigStore>().set_dbx_waiting(false);
    ui.global::<crate::ConfigStore>().set_gdrive_waiting(false);
    ui.global::<crate::ConfigStore>()
        .set_onedrive_waiting(false);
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

    let (connected, generic) = {
        let st = lock_app(app_state);
        (
            Cloud::ALL.map(|cloud| st.config.connected(cloud)),
            st.config.has_webdav() && !st.config.url.contains("/remote.php/dav"),
        )
    };
    for (cloud, connected) in Cloud::ALL.into_iter().zip(connected) {
        set_connected(cloud, ui, connected);
    }
    // Entry 0 of the list is Nextcloud, then the clouds, then WebDAV
    let provider = match connected.iter().position(|c| *c) {
        Some(index) => index as i32 + 1,
        None if generic => 4,
        None => 0,
    };
    ui.global::<crate::ConfigStore>()
        .set_cloud_provider(provider);

    for cloud in Cloud::ALL {
        setup_cloud(cloud, ui, app_state, &refresh);
    }
}
