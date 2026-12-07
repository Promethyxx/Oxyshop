use crate::expiry;
use crate::state::{lock_app, make_lots, App};
use crate::{AppWindow, RefreshFn, ToastFn};
use slint::ComponentHandle;
use std::sync::{Arc, Mutex};

fn open_add_lot(ui: &AppWindow, st: &mut App) {
    let key = st.expiry_edit_key.clone();
    let Some((cat, name)) = st.state.expiry_resolve_key(&key) else {
        return;
    };
    let qty = st.state.stock.iter().find(|s| s.cat == cat && s.name == name).map_or(0, |s| s.qty);
    let undated = (qty - st.state.expiry_dated(&cat, &name)).max(1);
    st.expiry_edit_lot = -1;
    ui.set_lot_modal_is_edit(false);
    ui.set_lot_modal_title(name.into());
    ui.set_lot_modal_qty_str(undated.to_string().into());
    ui.set_lot_modal_date_str("".into());
    ui.set_lot_modal_active(true);
}

pub fn setup(
    ui: &AppWindow,
    app_state: &Arc<Mutex<App>>,
    rs: &RefreshFn,
    rc: &RefreshFn,
    toast: &ToastFn,
) {
    ui.on_stock_open({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |gi| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = lock_app(&app);
            let Some(item) = st.state.stock.get(gi as usize).cloned() else {
                return;
            };
            st.expiry_edit_key = crate::data::AppState::checked_key(&item.cat, &item.name);
            if st.state.expiry_dated(&item.cat, &item.name) == 0 {
                open_add_lot(&ui, &mut st);
            } else {
                ui.set_dates_title(item.name.clone().into());
                ui.set_dates_lots(make_lots(&st.state, &item.cat, &item.name, st.lang_en));
                ui.set_dates_active(true);
            }
        }
    });

    ui.on_dates_close({
        let ui_weak = ui.as_weak();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_dates_active(false);
            }
        }
    });

    ui.on_dates_add({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.set_dates_active(false);
            open_add_lot(&ui, &mut lock_app(&app));
        }
    });

    ui.on_dates_edit({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |lot_idx| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = lock_app(&app);
            let Some(i) = st.state.expiry_find_key(&st.expiry_edit_key) else {
                return;
            };
            let Some(lot) = st.state.expiry[i].lots.get(lot_idx as usize) else {
                return;
            };
            let qty = lot.qty;
            let date_str = lot
                .date
                .as_deref()
                .and_then(expiry::from_iso)
                .map(expiry::to_display)
                .unwrap_or_default();
            let name = st.state.expiry[i].name.clone();
            st.expiry_edit_lot = lot_idx;
            drop(st);
            ui.set_dates_active(false);
            ui.set_lot_modal_is_edit(true);
            ui.set_lot_modal_title(name.into());
            ui.set_lot_modal_qty_str(qty.to_string().into());
            ui.set_lot_modal_date_str(date_str.into());
            ui.set_lot_modal_active(true);
        }
    });

    ui.on_lot_modal_cancel({
        let ui_weak = ui.as_weak();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_lot_modal_active(false);
            }
        }
    });

    ui.on_lot_modal_quick({
        let ui_weak = ui.as_weak();
        move |kind| {
            let Some(ui) = ui_weak.upgrade() else { return };
            if let Some(d) = expiry::quick_date(kind, expiry::today()) {
                ui.set_lot_modal_date_str(expiry::to_display(d).into());
            }
        }
    });

    ui.on_lot_modal_confirm({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let lang = lock_app(&app).lang_en;
            let is_edit = ui.get_lot_modal_is_edit();
            let date_raw = ui.get_lot_modal_date_str().to_string();
            if !is_edit && date_raw.trim().is_empty() {
                ui.set_lot_modal_active(false);
                return;
            }

            let qty: i32 = ui.get_lot_modal_qty_str().trim().parse().unwrap_or(0);
            if qty < 1 {
                toast(if lang { "⚠️ Quantity must be at least 1" } else { "⚠️ Quantité minimum : 1" });
                return;
            }

            let Some(date) = expiry::parse_date(&date_raw, expiry::today()) else {
                toast(if lang { "⚠️ Invalid date" } else { "⚠️ Date invalide" });
                return;
            };

            let mut st = lock_app(&app);
            let key = st.expiry_edit_key.clone();
            let Some((cat, name)) = st.state.expiry_resolve_key(&key) else {
                return;
            };
            if is_edit {
                let lot = st.expiry_edit_lot;
                if lot >= 0 {
                    st.state.expiry_set_lot(&key, lot as usize, qty, Some(date));
                }
            } else {
                st.state.expiry_add_lot(&cat, &name, qty, Some(date));
            }
            st.state.expiry_cover(&cat, &name);
            st.save();
            #[cfg(target_os = "android")]
            crate::notify::apply(&st);
            drop(st);
            ui.set_lot_modal_active(false);
            rs();
            rc();
            toast(&format!("✓ {}", name));
        }
    });

    ui.on_lot_modal_retire({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = lock_app(&app);
            let key = st.expiry_edit_key.clone();
            let lot = st.expiry_edit_lot;
            let name = ui.get_lot_modal_title().to_string();
            let taken = if lot >= 0 {
                st.state.expiry_retire(&key, lot as usize, i32::MAX).unwrap_or(0)
            } else {
                0
            };
            if taken > 0 {
                st.save();
            }
            drop(st);
            ui.set_lot_modal_active(false);
            if taken > 0 {
                toast(&format!("✓ −{} {}", taken, name));
            }
            rs();
            rc();
        }
    });

    ui.on_lot_modal_delete_lot({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = lock_app(&app);
            let key = st.expiry_edit_key.clone();
            let lot = st.expiry_edit_lot;
            let lang = st.lang_en;
            let removed = lot >= 0 && st.state.expiry_delete_lot(&key, lot as usize);
            if removed {
                st.save();
            }
            drop(st);
            ui.set_lot_modal_active(false);
            if removed {
                toast(if lang { "🗑️ Date deleted" } else { "🗑️ Date supprimée" });
            }
            rs();
        }
    });
}
