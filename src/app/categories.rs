use crate::app::state::{App, commit, hex_color, lock_app, make_cat_rows};
use crate::app::views::Views;
use crate::domain::categories::{CATEGORY_COLORS, CATEGORY_ICONS, display_name};
use crate::{AppWindow, CatRow, ToastFn};
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::sync::{Arc, Mutex};

pub fn icon_model() -> ModelRc<SharedString> {
    let icons: Vec<SharedString> = CATEGORY_ICONS.iter().map(|i| (*i).into()).collect();
    ModelRc::new(VecModel::from(icons))
}

pub fn color_model() -> ModelRc<Color> {
    let colors: Vec<Color> = CATEGORY_COLORS.iter().map(|c| hex_color(c)).collect();
    ModelRc::new(VecModel::from(colors))
}

pub fn setup(ui: &AppWindow, app_state: &Arc<Mutex<App>>, views: &Views, toast: &ToastFn) {
    let rs = &views.stock;
    let rc = &views.courses;
    ui.global::<crate::CategoryStore>().on_cat_add({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move || {
            lock_app(&app).category_edit = String::new();
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_is_edit(false);
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_deleting(false);
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_original("".into());
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_name("".into());
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_icon(CATEGORY_ICONS[0].into());
            ui.global::<crate::CategoryStore>().set_cat_modal_color(0);
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_active(true);
        }
    });

    ui.global::<crate::CategoryStore>().on_cat_edit({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |name| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = lock_app(&app);
            let Some(cat) = st
                .state
                .categories
                .iter()
                .find(|c| c.name == name.as_str())
                .cloned()
            else {
                return;
            };
            let color = CATEGORY_COLORS
                .iter()
                .position(|c| c.eq_ignore_ascii_case(&cat.color))
                .unwrap_or(0);
            let destinations: Vec<CatRow> = make_cat_rows(&st.state)
                .iter()
                .filter(|r| r.name != name)
                .collect();
            let count = st.state.category_count(&cat.name) as i32;
            st.category_edit = cat.name.clone();
            drop(st);
            ui.global::<crate::CategoryStore>()
                .set_cat_destinations(ModelRc::new(VecModel::from(destinations)));
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_is_edit(true);
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_deleting(false);
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_original(display_name(&cat.name).into());
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_name(display_name(&cat.name).into());
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_icon(cat.icon.into());
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_color(color as i32);
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_count(count);
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_active(true);
        }
    });

    ui.global::<crate::CategoryStore>().on_cat_cancel({
        let ui_weak = ui.as_weak();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<crate::CategoryStore>()
                    .set_cat_modal_active(false);
            }
        }
    });

    ui.global::<crate::CategoryStore>().on_cat_confirm({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let name = ui
                .global::<crate::CategoryStore>()
                .get_cat_modal_name()
                .trim()
                .to_string();
            if name.is_empty() {
                return;
            }
            let icon = ui
                .global::<crate::CategoryStore>()
                .get_cat_modal_icon()
                .to_string();
            let color = CATEGORY_COLORS
                .get(ui.global::<crate::CategoryStore>().get_cat_modal_color() as usize)
                .copied()
                .unwrap_or(CATEGORY_COLORS[0]);
            let is_edit = ui.global::<crate::CategoryStore>().get_cat_modal_is_edit();
            let done = commit(&app, &[&rs, &rc], |st| {
                let old = st.category_edit.clone();
                let done = if is_edit {
                    st.state.category_update(&old, &name, &icon, color)
                } else {
                    st.state.category_add(&name, &icon, color)
                };
                done.then_some(())
            });
            if done.is_none() {
                toast(&format!("⚠️ {}", t!("name_exists")));
                return;
            }
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_active(false);
            toast(&format!("✓ {name}"));
        }
    });

    ui.global::<crate::CategoryStore>().on_cat_delete({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let rc = rc.clone();
        let toast = toast.clone();
        move |move_to| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let deleted = commit(&app, &[&rs, &rc], |st| {
                let name = st.category_edit.clone();
                let dest = Some(move_to.as_str()).filter(|d| !d.is_empty());
                st.state.category_delete(&name, dest).then_some(name)
            });
            let Some(name) = deleted else { return };
            ui.global::<crate::CategoryStore>()
                .set_cat_modal_active(false);
            toast(&format!(
                "🗑️ {}",
                t!("category_deleted", name = display_name(&name))
            ));
        }
    });
}
