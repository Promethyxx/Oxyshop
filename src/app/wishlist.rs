use crate::app::state::{App, commit, lock_app};
use crate::app::views::Views;
use crate::domain::wishlist::{WishError, format_price, parse_details};
use crate::{AppWindow, ToastFn};
use slint::ComponentHandle;
use std::sync::{Arc, Mutex};

/// Stores the edit form and returns the new name, or the message to show.
fn apply_form(ui: &AppWindow, st: &mut App) -> Result<String, String> {
    let original = ui
        .global::<crate::WishlistStore>()
        .get_wish_modal_original();
    let name = ui
        .global::<crate::WishlistStore>()
        .get_wish_modal_name()
        .trim()
        .to_string();
    let details = parse_details(
        &ui.global::<crate::WishlistStore>().get_wish_modal_price(),
        &ui.global::<crate::WishlistStore>().get_wish_modal_qty(),
        &ui.global::<crate::WishlistStore>().get_wish_modal_shop(),
        &ui.global::<crate::WishlistStore>().get_wish_modal_style(),
        &ui.global::<crate::WishlistStore>().get_wish_modal_urgency(),
    )
    .ok_or_else(|| t!("wish_invalid_number").into_owned())?;
    st.state
        .wish_update(&original, &name, details)
        .map_err(|e| match e {
            WishError::EmptyName => t!("wish_empty_name").into_owned(),
            WishError::Duplicate => t!("already_listed").into_owned(),
            WishError::Missing => t!("wish_gone").into_owned(),
        })?;
    ui.global::<crate::WishlistStore>()
        .set_wish_modal_original(name.as_str().into());
    Ok(name)
}

pub fn setup(ui: &AppWindow, app_state: &Arc<Mutex<App>>, views: &Views, toast: &ToastFn) {
    let rs = &views.stock;
    let rc = &views.courses;
    ui.global::<crate::WishlistStore>().on_wish_add({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let name = ui
                .global::<crate::WishlistStore>()
                .get_wish_input()
                .to_string();
            if name.trim().is_empty() {
                return;
            }
            let added = commit(&app, &[&rs], |st| st.state.wish_add(&name).then_some(()));
            if added.is_none() {
                toast(&format!("⚠️ {}", t!("already_listed")));
                return;
            }
            ui.global::<crate::WishlistStore>()
                .set_wish_input("".into());
        }
    });

    ui.global::<crate::WishlistStore>().on_wish_view_changed({
        let rs = rs.clone();
        move || rs()
    });

    ui.global::<crate::WishlistStore>().on_wish_open({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |name| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let details = lock_app(&app).state.wish_details(&name);
            ui.global::<crate::WishlistStore>()
                .set_wish_modal_original(name.clone());
            ui.global::<crate::WishlistStore>()
                .set_wish_modal_name(name);
            ui.global::<crate::WishlistStore>().set_wish_modal_price(
                details
                    .price_cents
                    .map(format_price)
                    .unwrap_or_default()
                    .into(),
            );
            ui.global::<crate::WishlistStore>()
                .set_wish_modal_qty(details.qty.to_string().into());
            ui.global::<crate::WishlistStore>()
                .set_wish_modal_shop(details.shop.into());
            ui.global::<crate::WishlistStore>()
                .set_wish_modal_style(details.style.into());
            ui.global::<crate::WishlistStore>().set_wish_modal_urgency(
                details
                    .urgency
                    .map(|u| u.to_string())
                    .unwrap_or_default()
                    .into(),
            );
            ui.global::<crate::WishlistStore>()
                .set_wish_modal_active(true);
        }
    });

    ui.global::<crate::WishlistStore>().on_wish_cancel({
        let ui_weak = ui.as_weak();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<crate::WishlistStore>()
                    .set_wish_modal_active(false);
            }
        }
    });

    ui.global::<crate::WishlistStore>().on_wish_save({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut failure = None;
            let saved = commit(&app, &[], |st| {
                apply_form(&ui, st).map_err(|msg| failure = Some(msg)).ok()
            });
            if saved.is_some() {
                ui.global::<crate::WishlistStore>()
                    .set_wish_modal_active(false);
                rs();
            }
            if let Some(msg) = failure {
                toast(&format!("⚠️ {msg}"));
            }
        }
    });

    ui.global::<crate::WishlistStore>().on_wish_remove({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let name = ui
                .global::<crate::WishlistStore>()
                .get_wish_modal_original()
                .to_string();
            let removed = commit(&app, &[], |st| st.state.wish_remove(&name).then_some(()));
            ui.global::<crate::WishlistStore>()
                .set_wish_modal_active(false);
            if removed.is_some() {
                toast(&format!("✓ {name}"));
                rs();
            }
        }
    });

    ui.global::<crate::WishlistStore>().on_wish_to_stock({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move |cat| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut failure = None;
            let moved = commit(&app, &[], |st| {
                let name = apply_form(&ui, st)
                    .map_err(|msg| failure = Some(msg))
                    .ok()?;
                let done = st.state.wish_to_stock(&name, &cat);
                Some((name, done))
            });
            if let Some(msg) = failure {
                toast(&format!("⚠️ {msg}"));
            }
            let Some((name, done)) = moved else { return };
            ui.global::<crate::WishlistStore>()
                .set_wish_modal_active(false);
            rs();
            if done {
                toast(&format!("✓ {name} → {cat}"));
                rc();
            }
        }
    });
}
