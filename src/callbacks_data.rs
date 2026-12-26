//! Slint callbacks for stock, the modals (item/target/quantity), the
//! shopping list and meals.

use crate::data::{self, ACCENT_COLORS, AppState, Tolerance, accent_idx};
use crate::state::{App, lock_app};
#[cfg(target_os = "android")]
use crate::storage::export_json;
#[cfg(not(target_os = "android"))]
use crate::storage::{export_json_to, import_json};
use crate::{AppWindow, RefreshFn, ToastFn};
use slint::ComponentHandle;
use std::sync::{Arc, Mutex};

pub fn setup(
    ui: &AppWindow,
    app_state: &Arc<Mutex<App>>,
    rs: &RefreshFn,
    rc: &RefreshFn,
    rm: &RefreshFn,
    toast: &ToastFn,
) {
    setup_stock(ui, app_state, rs, rc, toast);
    setup_modals(ui, app_state, rs, rc, toast);
    setup_courses(ui, app_state, rs, rc, toast);
    setup_meals(ui, app_state, rm, toast);
}

fn setup_stock(
    ui: &AppWindow,
    app_state: &Arc<Mutex<App>>,
    rs: &RefreshFn,
    rc: &RefreshFn,
    toast: &ToastFn,
) {
    ui.on_stock_search_changed({
        let rs = rs.clone();
        move |_| rs()
    });

    ui.on_stock_add({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move |cat, name| {
            let name = name.trim();
            if name.is_empty() {
                return;
            }
            let mut st = lock_app(&app);
            st.ctx_target = -1;
            if !cat.is_empty() {
                if st.state.stock_taken(&cat, name, None) {
                    drop(st);
                    toast(&format!("⚠️ {}", t!("already_listed")));
                    return;
                }
                st.state.stock.push(data::StockItem {
                    name: name.to_string(),
                    cat: cat.to_string(),
                    qty: 0,
                    obj: 0,
                    tolerance: None,
                });
                st.state.categories_migrate();
                st.save();
                drop(st);
                toast(&format!("✓ {}", t!("added", name = name)));
                rs();
                rc();
                return;
            }
            let first = st.state.categories.first().map(|c| c.name.clone());
            drop(st);
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.set_item_modal_is_edit(false);
            ui.set_item_modal_name(name.into());
            ui.set_item_modal_cat(first.unwrap_or_default().into());
            ui.set_item_modal_qty_str("0".into());
            ui.set_item_modal_obj_str("0".into());
            ui.set_item_modal_tolerance_str("".into());
            ui.set_item_modal_tolerance_unit(0);
            ui.set_item_modal_active(true);
        }
    });

    ui.on_stock_inc({
        let app = app_state.clone();
        let rs = rs.clone();
        let rc = rc.clone();
        move |gi| {
            let mut st = lock_app(&app);
            if let Some(item) = st.state.stock.get_mut(gi as usize) {
                item.qty += 1;
            }
            st.save();
            drop(st);
            rs();
            rc();
        }
    });

    ui.on_stock_dec({
        let app = app_state.clone();
        let rs = rs.clone();
        let rc = rc.clone();
        move |gi| {
            let mut st = lock_app(&app);
            let used = st
                .state
                .stock
                .get_mut(gi as usize)
                .filter(|item| item.qty > 0)
                .map(|item| {
                    item.qty -= 1;
                    (item.cat.clone(), item.name.clone())
                });
            if let Some((cat, name)) = used {
                st.state.expiry_consume(&cat, &name, 1);
            }
            st.save();
            drop(st);
            rs();
            rc();
        }
    });

    ui.on_stock_export({
        let app = app_state.clone();
        let toast = toast.clone();
        move || {
            let st = lock_app(&app);

            // On desktop, the user picks the location and file name through
            // a "Save as" dialog.
            #[cfg(not(target_os = "android"))]
            let result = {
                let default_path = crate::storage::default_export_path();
                let dialog = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .set_file_name(
                        default_path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "oxyshop.json".to_string()),
                    );
                let dialog = match default_path.parent() {
                    Some(dir) => dialog.set_directory(dir),
                    None => dialog,
                };
                match dialog.save_file() {
                    Some(path) => export_json_to(&path, &st.state),
                    None => return, // Cancelled by the user
                }
            };

            #[cfg(target_os = "android")]
            let result = export_json(&st.config, &st.state);

            match result {
                Ok(path) => toast(&format!(
                    "📤 {} : {}",
                    t!("exported"),
                    path.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.to_string_lossy().to_string())
                )),
                Err(e) => toast(&format!("⚠️ {}", e)),
            }
        }
    });

    ui.on_stock_import({
        #[cfg(not(target_os = "android"))]
        let app = app_state.clone();
        #[cfg(not(target_os = "android"))]
        let rs = rs.clone();
        #[cfg(not(target_os = "android"))]
        let rc = rc.clone();
        let toast = toast.clone();
        move || {
            #[cfg(not(target_os = "android"))]
            {
                let file = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .pick_file();
                if let Some(path) = file {
                    let path_str = path.to_string_lossy().to_string();
                    match import_json(&path_str) {
                        Ok(new_state) => {
                            let count = new_state.stock.len();
                            let mut st = lock_app(&app);
                            st.state = new_state;
                            st.state.migrate();
                            st.save();
                            drop(st);
                            toast(&format!("📥 {}", t!("imported", count = count)));
                            rs();
                            rc();
                        }
                        Err(e) => toast(&format!("⚠️ {}", e)),
                    }
                }
            }
            #[cfg(target_os = "android")]
            toast(&format!("📥 {}", t!("use_config_import")));
        }
    });

    ui.on_stock_ctx_edit({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |gi| {
            lock_app(&app).ctx_target = gi;
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.set_ctx_target(gi);
            ui.set_ctx_active(true);
        }
    });

    ui.on_ctx_close({
        let ui_weak = ui.as_weak();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_ctx_active(false);
            }
        }
    });

    ui.on_ctx_edit({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move || {
            let st = lock_app(&app);
            let gi = st.ctx_target as usize;
            if let Some(item) = st.state.stock.get(gi) {
                let Some(ui) = ui_weak.upgrade() else { return };
                ui.set_item_modal_is_edit(true);
                ui.set_item_modal_name(item.name.clone().into());
                ui.set_item_modal_cat(item.cat.clone().into());
                ui.set_item_modal_qty_str(item.qty.to_string().into());
                ui.set_item_modal_obj_str(item.obj.to_string().into());
                ui.set_item_modal_tolerance_str(
                    item.tolerance
                        .map(|t| t.value.to_string())
                        .unwrap_or_default()
                        .into(),
                );
                ui.set_item_modal_tolerance_unit(item.tolerance.map_or(0, |t| t.unit_index()));
                ui.set_item_modal_active(true);
            }
        }
    });

    ui.on_ctx_obj({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move || {
            let st = lock_app(&app);
            let gi = st.ctx_target as usize;
            if let Some(item) = st.state.stock.get(gi) {
                let Some(ui) = ui_weak.upgrade() else { return };
                ui.set_obj_modal_item_name(item.name.clone().into());
                ui.set_obj_modal_value_str(item.obj.to_string().into());
                ui.set_obj_modal_active(true);
            }
        }
    });

    ui.on_ctx_delete({
        let app = app_state.clone();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move || {
            let mut st = lock_app(&app);
            let gi = st.ctx_target as usize;
            if let Some(removed) = st.state.stock_delete(gi) {
                st.save();
                drop(st);
                toast(&format!("🗑️ {}", t!("deleted", name = removed.name)));
                rs();
                rc();
            }
        }
    });

    ui.on_stock_obj_clicked({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |gi| {
            let mut st = lock_app(&app);
            if let Some(item) = st.state.stock.get(gi as usize) {
                let Some(ui) = ui_weak.upgrade() else { return };
                ui.set_obj_modal_item_name(item.name.clone().into());
                ui.set_obj_modal_value_str(item.obj.to_string().into());
                ui.set_obj_modal_active(true);
                st.ctx_target = gi;
            }
        }
    });
}

fn setup_modals(
    ui: &AppWindow,
    app_state: &Arc<Mutex<App>>,
    rs: &RefreshFn,
    rc: &RefreshFn,
    toast: &ToastFn,
) {
    // ── Item modal ────────────────────────────────────────────────────────

    ui.on_item_modal_cancel({
        let ui_weak = ui.as_weak();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_item_modal_active(false);
            }
        }
    });

    ui.on_item_modal_confirm({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let name = ui.get_item_modal_name().trim().to_string();
            if name.is_empty() {
                return;
            }
            let mut cat = ui.get_item_modal_cat().to_string();
            if cat.is_empty() {
                cat = crate::categories::FALLBACK_CATEGORY.to_string();
            }
            let qty: i32 = ui.get_item_modal_qty_str().parse().unwrap_or(0).max(0);
            let obj: i32 = ui.get_item_modal_obj_str().parse().unwrap_or(0).max(0);
            let is_edit = ui.get_item_modal_is_edit();
            let tolerance = Tolerance::parse(
                &ui.get_item_modal_tolerance_str(),
                ui.get_item_modal_tolerance_unit(),
            );

            let mut st = lock_app(&app);
            let gi = st.ctx_target as usize;

            let edited = (is_edit && gi < st.state.stock.len()).then_some(gi);
            let renamed = edited.is_none_or(|i| {
                let old = &st.state.stock[i];
                old.cat != cat || old.name.to_lowercase() != name.to_lowercase()
            });
            if renamed && st.state.stock_taken(&cat, &name, edited) {
                drop(st);
                toast(&format!("⚠️ {}", t!("already_listed")));
                return;
            }

            if edited.is_some() {
                let old = st.state.stock[gi].clone();
                let shared = st.state.shares_dates(gi);
                st.state.stock[gi] = data::StockItem {
                    name: name.clone(),
                    cat: cat.clone(),
                    qty,
                    obj,
                    tolerance,
                };
                if !shared {
                    st.state.expiry_rename(&old.cat, &old.name, &cat, &name);
                }
                st.state.expiry_consume(&cat, &name, old.qty - qty);
                toast(&format!("✓ {}", t!("edited", name = name)));
            } else {
                st.state.stock.push(data::StockItem {
                    name: name.clone(),
                    cat: cat.clone(),
                    qty,
                    obj,
                    tolerance,
                });
                toast(&format!("✓ {}", t!("added", name = name)));
            }
            st.state.categories_migrate();
            st.save();
            drop(st);
            ui.set_item_modal_active(false);
            ui.set_item_modal_is_edit(false);
            rs();
            rc();
        }
    });

    // ── Obj modal ─────────────────────────────────────────────────────────

    ui.on_obj_modal_cancel({
        let ui_weak = ui.as_weak();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_obj_modal_active(false);
            }
        }
    });

    ui.on_obj_modal_confirm({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let val: i32 = ui.get_obj_modal_value_str().parse().unwrap_or(0).max(0);
            let mut st = lock_app(&app);
            let gi = st.ctx_target as usize;
            if gi < st.state.stock.len() {
                st.state.stock[gi].obj = val;
                st.save();
                drop(st);
                toast(&format!("✓ {}", t!("target_updated")));
                rs();
                rc();
            }
            ui.set_obj_modal_active(false);
        }
    });

    // ── Qty modal ─────────────────────────────────────────────────────────

    ui.on_stock_qty_clicked({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |gi| {
            let mut st = lock_app(&app);
            if let Some(item) = st.state.stock.get(gi as usize) {
                let Some(ui) = ui_weak.upgrade() else { return };
                ui.set_qty_modal_item_name(item.name.clone().into());
                ui.set_qty_modal_value_str(item.qty.to_string().into());
                ui.set_qty_modal_active(true);
                st.ctx_target = gi;
            }
        }
    });

    ui.on_qty_modal_cancel({
        let ui_weak = ui.as_weak();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_qty_modal_active(false);
            }
        }
    });

    ui.on_qty_modal_confirm({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let val: i32 = ui.get_qty_modal_value_str().parse().unwrap_or(0).max(0);
            let mut st = lock_app(&app);
            let gi = st.ctx_target as usize;
            if gi < st.state.stock.len() {
                let old_qty = st.state.stock[gi].qty;
                let cat = st.state.stock[gi].cat.clone();
                let name = st.state.stock[gi].name.clone();
                st.state.stock[gi].qty = val;
                st.state.expiry_consume(&cat, &name, old_qty - val);
                st.save();
                drop(st);
                toast(&format!("✓ {}", t!("quantity_updated")));
                rs();
                rc();
            }
            ui.set_qty_modal_active(false);
        }
    });
}

fn setup_courses(
    ui: &AppWindow,
    app_state: &Arc<Mutex<App>>,
    rs: &RefreshFn,
    rc: &RefreshFn,
    toast: &ToastFn,
) {
    ui.on_course_search_changed({
        let rc = rc.clone();
        move |_| rc()
    });

    ui.on_course_toggle({
        let app = app_state.clone();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move |gi, new_checked| {
            let mut st = lock_app(&app);
            let gi = gi as usize;
            if gi < st.state.stock.len() {
                let k = {
                    let item = &st.state.stock[gi];
                    AppState::checked_key(&item.cat, &item.name)
                };
                let need = {
                    let item = &st.state.stock[gi];
                    (item.obj - item.qty).max(0)
                };
                let name = st.state.stock[gi].name.clone();
                let cat = st.state.stock[gi].cat.clone();
                st.state.checked.insert(k, new_checked);
                if new_checked {
                    st.state.stock[gi].qty += need;
                    toast(&format!("✓ +{} {}", need, name));
                } else {
                    st.state.stock[gi].qty = (st.state.stock[gi].qty - need).max(0);
                    let left = st.state.stock[gi].qty;
                    st.state.expiry_trim(&cat, &name, left);
                }
                st.save();
            }
            drop(st);
            rs();
            rc();
        }
    });

    ui.on_offstock_add({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rc = rc.clone();
        let toast = toast.clone();
        move |name| {
            let Some(ui) = ui_weak.upgrade() else { return };
            if name.trim().is_empty() {
                return;
            }
            let mut st = lock_app(&app);
            if !st.state.offstock_add(&name) {
                drop(st);
                toast(&format!("⚠️ {}", t!("already_listed")));
                return;
            }
            st.save();
            drop(st);
            ui.set_offstock_input("".into());
            rc();
        }
    });

    ui.on_offstock_toggle({
        let app = app_state.clone();
        let rc = rc.clone();
        move |name, done| {
            let mut st = lock_app(&app);
            if st.state.offstock_toggle(&name, done) {
                st.save();
            }
            drop(st);
            rc();
        }
    });

    ui.on_offstock_clear({
        let app = app_state.clone();
        let rc = rc.clone();
        move || {
            let mut st = lock_app(&app);
            st.state.offstock_clear_done();
            st.save();
            drop(st);
            rc();
        }
    });

    ui.on_courses_reset({
        let app = app_state.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move || {
            let mut st = lock_app(&app);
            st.state.checked.clear();
            st.save();
            drop(st);
            toast(&format!("🔄 {}", t!("reset")));
            rc();
        }
    });
}

fn setup_meals(ui: &AppWindow, app_state: &Arc<Mutex<App>>, rm: &RefreshFn, toast: &ToastFn) {
    ui.on_meal_add({
        let ui_weak = ui.as_weak();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.set_meal_modal_is_edit(false);
            ui.set_meal_modal_time("".into());
            ui.set_meal_modal_label("".into());
            ui.set_meal_modal_content("".into());
            ui.set_meal_modal_accent_idx(0);
            ui.set_meal_modal_active(true);
        }
    });

    ui.on_meal_edit_open({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |idx| {
            let mut st = lock_app(&app);
            st.meal_target = idx;
            let i = idx as usize;
            if i < st.state.meals.len() {
                let m = &st.state.meals[i];
                let time = m.time.clone();
                let label = m.label.clone();
                let content = m.content.clone();
                let aidx = accent_idx(&m.accent);
                drop(st);
                let Some(ui) = ui_weak.upgrade() else { return };
                ui.set_meal_modal_is_edit(true);
                ui.set_meal_modal_time(time.into());
                ui.set_meal_modal_label(label.into());
                ui.set_meal_modal_content(content.into());
                ui.set_meal_modal_accent_idx(aidx);
                ui.set_meal_modal_active(true);
            }
        }
    });

    ui.on_meal_modal_cancel({
        let ui_weak = ui.as_weak();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_meal_modal_active(false);
            }
        }
    });

    ui.on_meal_modal_confirm({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rm = rm.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let time = ui.get_meal_modal_time().to_string();
            let label = ui.get_meal_modal_label().to_string();
            if label.trim().is_empty() {
                return;
            }
            let content = ui.get_meal_modal_content().to_string();
            let aidx = ui.get_meal_modal_accent_idx() as usize;
            let accent = ACCENT_COLORS
                .get(aidx)
                .copied()
                .unwrap_or("#E8A87C")
                .to_string();
            let is_edit = ui.get_meal_modal_is_edit();

            let mut st = lock_app(&app);
            let entry = data::MealEntry {
                time,
                label: label.clone(),
                accent,
                content,
            };
            let msg = if is_edit {
                let i = st.meal_target as usize;
                if i < st.state.meals.len() {
                    st.state.meals[i] = entry;
                }
                format!("✓ {}", t!("edited", name = label))
            } else {
                st.state.meals.push(entry);
                format!("✓ {}", t!("added", name = label))
            };
            st.save();
            drop(st);
            toast(&msg);
            ui.set_meal_modal_active(false);
            rm();
        }
    });

    ui.on_meal_delete({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rm = rm.clone();
        let toast = toast.clone();
        move |idx| {
            let mut st = lock_app(&app);
            let i = idx as usize;
            if i < st.state.meals.len() {
                let name = st.state.meals[i].label.clone();
                st.state.meals.remove(i);
                st.save();
                drop(st);
                let Some(ui) = ui_weak.upgrade() else { return };
                ui.set_meal_modal_active(false);
                let msg = format!("🗑️ {}", t!("deleted", name = name));
                toast(&msg);
                rm();
            }
        }
    });
}
