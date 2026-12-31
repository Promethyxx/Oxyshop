//! Slint callbacks for stock, the modals (item/target/quantity), the
//! shopping list and meals.

use crate::data::{self, ACCENT_COLORS, Tolerance, accent_idx};
use crate::state::{App, bought_key, commit, lock_app};
use crate::stock::Product;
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
    ui.global::<crate::StockStore>().on_stock_search_changed({
        let rs = rs.clone();
        move |_| rs()
    });

    ui.global::<crate::StockStore>().on_stock_add({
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
            st.ctx_target = None;
            if !cat.is_empty() {
                drop(st);
                let added = commit(&app, &[&rs, &rc], |st| {
                    if st.state.stock_taken(&cat, name, None) {
                        return None;
                    }
                    st.state.stock.push(data::StockItem {
                        name: name.to_string(),
                        cat: cat.to_string(),
                        qty: 0,
                        obj: 0,
                        tolerance: None,
                    });
                    st.state.categories_migrate();
                    Some(())
                });
                toast(&match added {
                    Some(()) => format!("✓ {}", t!("added", name = name)),
                    None => format!("⚠️ {}", t!("already_listed")),
                });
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

    ui.global::<crate::StockStore>().on_stock_inc({
        let app = app_state.clone();
        let rs = rs.clone();
        let rc = rc.clone();
        move |item| {
            let product = Product::from(&item);
            commit(&app, &[&rs, &rc], |st| {
                let index = st.state.stock_locate(&product)?;
                st.state.stock_add_one(index);
                Some(())
            });
        }
    });

    ui.global::<crate::StockStore>().on_stock_dec({
        let app = app_state.clone();
        let rs = rs.clone();
        let rc = rc.clone();
        move |item| {
            let product = Product::from(&item);
            commit(&app, &[&rs, &rc], |st| {
                let index = st.state.stock_locate(&product)?;
                st.state.stock_use_one(index);
                Some(())
            });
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

    ui.global::<crate::StockStore>().on_stock_ctx_edit({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |item| {
            lock_app(&app).ctx_target = Some(Product::from(&item));
            let Some(ui) = ui_weak.upgrade() else { return };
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
            if let Some(item) = st.ctx_index().and_then(|i| st.state.stock.get(i)) {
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
            if let Some(item) = st.ctx_index().and_then(|i| st.state.stock.get(i)) {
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
            let removed = commit(&app, &[&rs, &rc], |st| {
                let index = st.ctx_index()?;
                st.state.stock_delete(index)
            });
            if let Some(removed) = removed {
                toast(&format!("🗑️ {}", t!("deleted", name = removed.name)));
            }
        }
    });

    ui.global::<crate::StockStore>().on_stock_obj_clicked({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |clicked| {
            let mut st = lock_app(&app);
            let product = Product::from(&clicked);
            if let Some(item) = st
                .state
                .stock_locate(&product)
                .and_then(|i| st.state.stock.get(i))
            {
                let Some(ui) = ui_weak.upgrade() else { return };
                ui.set_obj_modal_item_name(item.name.clone().into());
                ui.set_obj_modal_value_str(item.obj.to_string().into());
                ui.set_obj_modal_active(true);
                st.ctx_target = Some(product);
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

            let saved = commit(&app, &[&rs, &rc], |st| {
                let edited = st.ctx_index().filter(|_| is_edit);
                let item = data::StockItem {
                    name: name.clone(),
                    cat,
                    qty,
                    obj,
                    tolerance,
                };
                let target = edited.map(|hint| Product {
                    cat: item.cat.clone(),
                    name: item.name.clone(),
                    hint,
                });
                st.state.stock_put(edited, item).ok()?;
                if target.is_some() {
                    st.ctx_target = target;
                }
                Some(edited.is_some())
            });
            let Some(edited) = saved else {
                toast(&format!("⚠️ {}", t!("already_listed")));
                return;
            };
            let done = if edited {
                t!("edited", name = name)
            } else {
                t!("added", name = name)
            };
            toast(&format!("✓ {done}"));
            ui.set_item_modal_active(false);
            ui.set_item_modal_is_edit(false);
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
            let done = commit(&app, &[&rs, &rc], |st| {
                let index = st.ctx_index()?;
                st.state.stock_set_target(index, val).then_some(())
            });
            if done.is_some() {
                toast(&format!("✓ {}", t!("target_updated")));
            }
            ui.set_obj_modal_active(false);
        }
    });

    // ── Qty modal ─────────────────────────────────────────────────────────

    ui.global::<crate::StockStore>().on_stock_qty_clicked({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |clicked| {
            let mut st = lock_app(&app);
            let product = Product::from(&clicked);
            if let Some(item) = st
                .state
                .stock_locate(&product)
                .and_then(|i| st.state.stock.get(i))
            {
                let Some(ui) = ui_weak.upgrade() else { return };
                ui.set_qty_modal_item_name(item.name.clone().into());
                ui.set_qty_modal_value_str(item.qty.to_string().into());
                ui.set_qty_modal_active(true);
                st.ctx_target = Some(product);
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
            let done = commit(&app, &[&rs, &rc], |st| {
                let index = st.ctx_index()?;
                st.state.stock_set_quantity(index, val).then_some(())
            });
            if done.is_some() {
                toast(&format!("✓ {}", t!("quantity_updated")));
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
    ui.global::<crate::CoursesStore>()
        .on_course_search_changed({
            let rc = rc.clone();
            move |_| rc()
        });

    ui.global::<crate::CoursesStore>().on_course_toggle({
        let app = app_state.clone();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move |ticked, new_checked| {
            let product = Product::from(&ticked);
            commit(&app, &[&rs, &rc], |st| {
                let gi = st.state.stock_locate(&product)?;
                let item = st.state.stock.get(gi)?;
                let (name, cat) = (item.name.clone(), item.cat.clone());
                let key = bought_key(&st.config.active_profile, &cat, &name);
                if new_checked {
                    if let Some(need) = st.state.shopping_tick(gi) {
                        st.bought.insert(key, need);
                        toast(&format!("✓ +{need} {name}"));
                    }
                } else if let Some(added) = st.bought.remove(&key) {
                    st.state.shopping_untick(gi, added);
                }
                Some(())
            });
        }
    });

    ui.global::<crate::CoursesStore>().on_offstock_add({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rc = rc.clone();
        let toast = toast.clone();
        move |name| {
            let Some(ui) = ui_weak.upgrade() else { return };
            if name.trim().is_empty() {
                return;
            }
            let added = commit(&app, &[&rc], |st| {
                st.state.offstock_add(&name).then_some(())
            });
            if added.is_none() {
                toast(&format!("⚠️ {}", t!("already_listed")));
                return;
            }
            ui.global::<crate::CoursesStore>()
                .set_offstock_input("".into());
        }
    });

    ui.global::<crate::CoursesStore>().on_offstock_toggle({
        let app = app_state.clone();
        let rc = rc.clone();
        move |name, done| {
            commit(&app, &[], |st| {
                st.state.offstock_toggle(&name, done).then_some(())
            });
            rc();
        }
    });

    ui.global::<crate::CoursesStore>().on_offstock_clear({
        let app = app_state.clone();
        let rc = rc.clone();
        move || {
            commit(&app, &[&rc], |st| {
                st.state.offstock_clear_done();
                st.bought.clear();
                Some(())
            });
        }
    });

    ui.global::<crate::CoursesStore>().on_courses_reset({
        let app = app_state.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move || {
            commit(&app, &[&rc], |st| {
                st.state.checked.clear();
                st.bought.clear();
                Some(())
            });
            toast(&format!("🔄 {}", t!("reset")));
        }
    });
}

fn setup_meals(ui: &AppWindow, app_state: &Arc<Mutex<App>>, rm: &RefreshFn, toast: &ToastFn) {
    ui.global::<crate::MenuStore>().on_meal_add({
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

    ui.global::<crate::MenuStore>().on_meal_edit_open({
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

            let entry = data::MealEntry {
                time,
                label: label.clone(),
                accent,
                content,
            };
            commit(&app, &[&rm], |st| {
                if is_edit {
                    let i = st.meal_target as usize;
                    if i < st.state.meals.len() {
                        st.state.meals[i] = entry;
                    }
                } else {
                    st.state.meals.push(entry);
                }
                Some(())
            });
            let done = if is_edit {
                t!("edited", name = label)
            } else {
                t!("added", name = label)
            };
            toast(&format!("✓ {done}"));
            ui.set_meal_modal_active(false);
        }
    });

    ui.on_meal_delete({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rm = rm.clone();
        let toast = toast.clone();
        move |idx| {
            let removed = commit(&app, &[], |st| {
                let i = idx as usize;
                (i < st.state.meals.len()).then(|| st.state.meals.remove(i).label)
            });
            let Some(name) = removed else { return };
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.set_meal_modal_active(false);
            toast(&format!("🗑️ {}", t!("deleted", name = name)));
            rm();
        }
    });
}
