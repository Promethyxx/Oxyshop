use crate::callbacks_nextcloud::open_browser;
use crate::data;
use crate::dropbox;
use crate::state::{lock_app, App};
use crate::storage::{backup_local_fn, dropbox_fetch, make_client, save_config};
use crate::{AppWindow, RefreshFn, ToastFn};
use slint::ComponentHandle;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const GIVE_UP_AFTER: Duration = Duration::from_secs(10 * 60);

/// Only the latest attempt counts: starting or cancelling one retires the others.
static ATTEMPT: AtomicU64 = AtomicU64::new(0);

#[derive(Clone)]
struct Refresh {
    all: Vec<RefreshFn>,
    toast: ToastFn,
}

struct Connected {
    token: String,
    remote: Option<data::AppState>,
}

fn wait_for_login(attempt: u64) -> Result<Option<Connected>, String> {
    let client = make_client()?;
    let login = dropbox::start()?;
    if !open_browser(&login.url) {
        return Err("browser".to_string());
    }
    let cancelled = || ATTEMPT.load(Ordering::SeqCst) != attempt;
    let Some(code) = login.wait(GIVE_UP_AFTER, cancelled)? else {
        return Ok(None);
    };
    let token = login.finish(&dropbox::Api::default(), &client, &code)?;
    let remote = dropbox_fetch(&client, &token)?;
    Ok(Some(Connected { token, remote }))
}

fn apply(ui: &AppWindow, app: &Arc<Mutex<App>>, connected: Connected, refresh: &Refresh) {
    let mut st = lock_app(app);
    // With WebDAV already in use, the data on screen is the reference.
    let remote = connected.remote.filter(|_| !st.config.has_webdav());
    st.config.dropbox_token = connected.token;
    if let Err(e) = save_config(&st.config) {
        eprintln!("Écriture config échouée : {e}");
    }
    let loaded = remote.is_some();
    if let Some(mut remote) = remote {
        backup_local_fn(&st.config, &st.state);
        if remote.meals.is_empty() {
            remote.meals = data::default_meals();
        }
        remote.migrate();
        st.state = remote;
    }
    st.dav_ok = true;
    st.save();
    drop(st);
    ui.set_dbx_connected(true);
    for f in &refresh.all {
        f();
    }
    let message = if loaded { t!("connected_loaded") } else { t!("connected_uploaded") };
    (refresh.toast)(&format!("✅ {message}"));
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
        (st.config.has_dropbox(), st.config.has_webdav() && !st.config.url.contains("/remote.php/dav"))
    };
    ui.set_dbx_connected(connected);
    ui.set_cloud_provider(if connected { 1 } else if generic { 2 } else { 0 });

    ui.on_dbx_connect({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let refresh = refresh.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let attempt = ATTEMPT.fetch_add(1, Ordering::SeqCst) + 1;
            if ui.get_dbx_waiting() {
                ui.set_dbx_waiting(false);
                return;
            }
            ui.set_dbx_waiting(true);

            let app = app.clone();
            let ui_weak = ui.as_weak();
            let refresh = refresh.clone();
            std::thread::spawn(move || {
                let result = wait_for_login(attempt);
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = ui_weak.upgrade() else { return };
                    if ATTEMPT.load(Ordering::SeqCst) != attempt {
                        return;
                    }
                    ui.set_dbx_waiting(false);
                    match result {
                        Ok(Some(connected)) => apply(&ui, &app, connected, &refresh),
                        Ok(None) => {}
                        Err(e) => (refresh.toast)(&format!("⚠️ Dropbox : {e}")),
                    }
                });
            });
        }
    });

    ui.on_dbx_disconnect({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move || {
            {
                let mut st = lock_app(&app);
                st.config.dropbox_token.clear();
                if let Err(e) = save_config(&st.config) {
                    eprintln!("Écriture config échouée : {e}");
                }
                st.dav_ok = st.dav_ok && st.config.has_webdav();
            }
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.set_dbx_connected(false);
            for f in &refresh.all {
                f();
            }
        }
    });
}
