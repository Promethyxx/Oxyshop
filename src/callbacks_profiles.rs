//! Profiles (one data set each, cloud settings shared) and the data reset.

use crate::data::AppState;
use crate::profiles::{self, MAIN, Profile};
use crate::state::{App, lock_app};
use crate::storage::{
    DavConfig, delete_local_data, load_local, save_config, sync_load, sync_profiles,
};
use crate::{AppWindow, ProfileRow, RefreshFn, ToastFn};
use crate::{callbacks_cloud, callbacks_nextcloud};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Only the latest requested switch counts.
static SWITCH: AtomicU64 = AtomicU64::new(0);

fn is_blank(state: &AppState) -> bool {
    state.stock.is_empty()
        && state.meals.is_empty()
        && state.expiry.is_empty()
        && state.wishlist.is_empty()
        && state.offstock.is_empty()
}

fn now_ts() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn display_name(profile: &Profile) -> String {
    if profile.name.is_empty() {
        t!("profile_main").into_owned()
    } else {
        profile.name.clone()
    }
}

fn save_settings(config: &DavConfig) {
    if let Err(e) = save_config(config) {
        eprintln!("Écriture config échouée : {e}");
    }
}

pub fn show(ui: &AppWindow, config: &DavConfig) {
    let rows: Vec<ProfileRow> = config
        .live_profiles()
        .map(|p| ProfileRow {
            slug: p.slug.clone().into(),
            name: display_name(p).into(),
            active: p.slug == config.active_profile,
        })
        .collect();
    let active = rows
        .iter()
        .find(|r| r.active)
        .map(|r| r.name.clone())
        .unwrap_or_default();
    ui.set_active_profile_name(active);
    ui.set_profiles(ModelRc::new(VecModel::from(rows)));
}

pub fn sync_at_startup(config: &mut DavConfig) {
    let main_is_empty = load_local(&config.for_profile(MAIN)).is_none_or(|s| is_blank(&s));
    match sync_profiles(config, main_is_empty) {
        Ok(list) => {
            config.profiles = list;
            config.normalize_profiles();
            save_settings(config);
        }
        Err(e) => eprintln!("profiles: {e}"),
    }
}

fn refresh_all(refreshers: &[RefreshFn]) {
    for refresh in refreshers {
        refresh();
    }
}

fn cancel_logins(ui: &AppWindow) {
    callbacks_cloud::cancel(ui);
    callbacks_nextcloud::cancel(ui);
}

fn activate(st: &mut App, slug: &str, incoming: AppState) {
    let outgoing = st.config.active_profile.clone();
    let previous = std::mem::replace(&mut st.state, incoming);
    st.session_states.insert(outgoing, previous);
    st.state.migrate();
    st.config.active_profile = slug.to_string();
    st.ctx_target = -1;
    st.meal_target = -1;
    st.category_edit.clear();
    st.expiry_edit_key.clear();
    st.expiry_edit_lot = -1;
    save_settings(&st.config);
    #[cfg(any(target_os = "android", target_os = "windows"))]
    crate::notify::write_snapshot(st);
}

/// A profile already opened in this session comes from memory, otherwise from the cloud
/// and then from the local file.
fn switch(ui: &AppWindow, app: &Arc<Mutex<App>>, slug: String, refreshers: &[RefreshFn]) {
    let attempt = SWITCH.fetch_add(1, Ordering::SeqCst) + 1;
    let (target, cached) = {
        let mut st = lock_app(app);
        if st.config.active_profile == slug {
            return;
        }
        cancel_logins(ui);
        (
            st.config.for_profile(&slug),
            st.session_states.remove(&slug),
        )
    };

    if let Some(state) = cached {
        let mut st = lock_app(app);
        activate(&mut st, &slug, state);
        show(ui, &st.config);
        drop(st);
        refresh_all(refreshers);
        return;
    }

    let app = app.clone();
    let ui_weak = ui.as_weak();
    let refreshers = refreshers.to_vec();
    std::thread::spawn(move || {
        let remote = target.sync_configured().then(|| sync_load(&target));
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            if SWITCH.load(Ordering::SeqCst) != attempt {
                return;
            }
            let synced = matches!(remote, Some(Ok(_)));
            let mut conflicts = Vec::new();
            let (incoming, error) = match remote {
                Some(Ok((state, found))) => {
                    conflicts = found;
                    (Some(state), None)
                }
                Some(Err(e)) => (load_local(&target), Some(e)),
                None => (
                    Some(load_local(&target).unwrap_or_else(AppState::with_defaults)),
                    None,
                ),
            };
            let Some(incoming) = incoming else {
                ui.set_toast_msg(format!("⚠️ {}", error.unwrap_or_default()).into());
                ui.set_toast_show(true);
                let ui_weak = ui.as_weak();
                slint::Timer::single_shot(std::time::Duration::from_secs(3), move || {
                    if let Some(ui) = ui_weak.upgrade() {
                        ui.set_toast_show(false);
                    }
                });
                return;
            };
            {
                let mut st = lock_app(&app);
                activate(&mut st, &slug, incoming);
                if target.sync_configured() {
                    st.dav_ok = synced;
                }
                st.conflicts.insert(slug.clone(), conflicts);
                show(&ui, &st.config);
            }
            refresh_all(&refreshers);
        });
    });
}

/// Exchanges the profile list with the cloud, leaving a profile deleted elsewhere.
pub fn resync(ui: &AppWindow, app: &Arc<Mutex<App>>, refreshers: &[RefreshFn]) {
    let (config, main_is_empty) = {
        let st = lock_app(app);
        if !st.config.sync_configured() {
            return;
        }
        let main_is_empty = if st.config.active_profile == MAIN {
            is_blank(&st.state)
        } else {
            load_local(&st.config.for_profile(MAIN)).is_none_or(|s| is_blank(&s))
        };
        (st.config.clone(), main_is_empty)
    };
    let app = app.clone();
    let ui_weak = ui.as_weak();
    let refreshers = refreshers.to_vec();
    std::thread::spawn(move || {
        let result = sync_profiles(&config, main_is_empty);
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let merged = match result {
                Ok(list) => list,
                Err(e) => {
                    eprintln!("profiles: {e}");
                    return;
                }
            };
            let next = {
                let mut st = lock_app(&app);
                let mut list = profiles::reconcile(&st.config.profiles, &merged, false);
                if main_is_empty && merged.iter().all(|p| p.slug != MAIN) {
                    list.retain(|p| !profiles::is_untouched_main(p));
                }
                st.config.profiles = list;
                save_settings(&st.config);
                show(&ui, &st.config);
                let active = &st.config.active_profile;
                if st.config.live_profiles().any(|p| &p.slug == active) {
                    None
                } else {
                    st.config.live_profiles().next().map(|p| p.slug.clone())
                }
            };
            if let Some(slug) = next {
                switch(&ui, &app, slug, &refreshers);
            }
        });
    });
}

fn name_taken(config: &DavConfig, name: &str, except: Option<&str>) -> bool {
    let wanted = name.to_lowercase();
    config
        .live_profiles()
        .filter(|p| Some(p.slug.as_str()) != except)
        .any(|p| display_name(p).to_lowercase() == wanted)
}

pub fn setup(
    ui: &AppWindow,
    app_state: &Arc<Mutex<App>>,
    refreshers: &[&RefreshFn],
    toast: &ToastFn,
) {
    let refreshers: Vec<RefreshFn> = refreshers.iter().map(|f| (*f).clone()).collect();
    show(ui, &lock_app(app_state).config);

    ui.on_profile_add({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let refreshers = refreshers.clone();
        let toast = toast.clone();
        move |name: SharedString| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let name = name.trim().to_string();
            if name.is_empty() {
                return;
            }
            let unique = match getrandom::u32() {
                Ok(v) => v,
                Err(e) => {
                    toast(&format!("⚠️ {e}"));
                    return;
                }
            };
            {
                let mut st = lock_app(&app);
                if name_taken(&st.config, &name, None) {
                    drop(st);
                    toast(&format!("⚠️ {}", t!("name_exists")));
                    return;
                }
                SWITCH.fetch_add(1, Ordering::SeqCst);
                cancel_logins(&ui);
                let slug = profiles::new_slug(&name, unique);
                st.config.profiles.push(Profile {
                    slug: slug.clone(),
                    name: name.clone(),
                    updated: now_ts(),
                    deleted: false,
                });
                activate(&mut st, &slug, AppState::with_defaults());
                st.save();
                show(&ui, &st.config);
            }
            refresh_all(&refreshers);
            toast(&format!("✅ {}", t!("added", name = name)));
            resync(&ui, &app, &refreshers);
        }
    });

    ui.on_profile_use({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let refreshers = refreshers.clone();
        move |slug: SharedString| {
            let Some(ui) = ui_weak.upgrade() else { return };
            switch(&ui, &app, slug.to_string(), &refreshers);
        }
    });

    ui.on_profile_rename({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let refreshers = refreshers.clone();
        let toast = toast.clone();
        move |slug: SharedString, name: SharedString| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let name = name.trim().to_string();
            {
                let mut st = lock_app(&app);
                if name.is_empty() || name_taken(&st.config, &name, Some(slug.as_str())) {
                    show(&ui, &st.config);
                    drop(st);
                    if !name.is_empty() {
                        toast(&format!("⚠️ {}", t!("name_exists")));
                    }
                    return;
                }
                let Some(profile) = st
                    .config
                    .profiles
                    .iter_mut()
                    .find(|p| p.slug == slug.as_str() && !p.deleted)
                else {
                    return;
                };
                if display_name(profile) == name {
                    return;
                }
                profile.name = name.clone();
                profile.updated = now_ts();
                save_settings(&st.config);
                show(&ui, &st.config);
            }
            toast(&format!("✅ {}", t!("edited", name = name)));
            resync(&ui, &app, &refreshers);
        }
    });

    ui.on_profile_delete({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let refreshers = refreshers.clone();
        let toast = toast.clone();
        move |slug: SharedString| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let name = {
                let mut st = lock_app(&app);
                if st.config.active_profile == slug.as_str() {
                    return;
                }
                let Some(profile) = st
                    .config
                    .profiles
                    .iter_mut()
                    .find(|p| p.slug == slug.as_str() && !p.deleted)
                else {
                    return;
                };
                let name = display_name(profile);
                profile.deleted = true;
                profile.updated = now_ts();
                SWITCH.fetch_add(1, Ordering::SeqCst);
                st.session_states.remove(slug.as_str());
                delete_local_data(&st.config.for_profile(&slug));
                save_settings(&st.config);
                show(&ui, &st.config);
                name
            };
            toast(&format!("🗑️ {}", t!("deleted", name = name)));
            resync(&ui, &app, &refreshers);
        }
    });

    ui.on_data_reset({
        let app = app_state.clone();
        let refreshers = refreshers.clone();
        let toast = toast.clone();
        move || {
            lock_app(&app).reset_profile();
            refresh_all(&refreshers);
            toast(&format!("🗑️ {}", t!("reset")));
        }
    });

    ui.on_profiles_relabel({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                show(&ui, &lock_app(&app).config);
            }
        }
    });
}
