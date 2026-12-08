use crate::state::{App, lock_app};
use crate::{AppWindow, RefreshFn, ToastFn};
use slint::ComponentHandle;
use std::sync::{Arc, Mutex};

pub fn setup(
    ui: &AppWindow,
    app_state: &Arc<Mutex<App>>,
    rs: &RefreshFn,
    rc: &RefreshFn,
    toast: &ToastFn,
) {
    ui.on_wish_add({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let name = ui.get_wish_input().to_string();
            if name.trim().is_empty() {
                return;
            }
            let mut st = lock_app(&app);
            if !st.state.wish_add(&name) {
                let lang = st.lang_en;
                drop(st);
                toast(if lang {
                    "⚠️ Already in the list"
                } else {
                    "⚠️ Déjà dans la liste"
                });
                return;
            }
            st.save();
            drop(st);
            ui.set_wish_input("".into());
            rs();
        }
    });

    ui.on_wish_open({
        let ui_weak = ui.as_weak();
        move |name| {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_wish_modal_name(name);
                ui.set_wish_modal_active(true);
            }
        }
    });

    ui.on_wish_cancel({
        let ui_weak = ui.as_weak();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_wish_modal_active(false);
            }
        }
    });

    ui.on_wish_remove({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let name = ui.get_wish_modal_name().to_string();
            let mut st = lock_app(&app);
            let done = st.state.wish_remove(&name);
            if done {
                st.save();
            }
            drop(st);
            ui.set_wish_modal_active(false);
            if done {
                toast(&format!("✓ {name}"));
                rs();
            }
        }
    });

    ui.on_wish_to_stock({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move |cat| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let name = ui.get_wish_modal_name().to_string();
            let mut st = lock_app(&app);
            let done = st.state.wish_to_stock(&name, &cat);
            if done {
                st.save();
            }
            drop(st);
            ui.set_wish_modal_active(false);
            if done {
                toast(&format!("✓ {name} → {cat}"));
                rs();
                rc();
            }
        }
    });
}
