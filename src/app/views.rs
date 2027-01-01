//! What redraws each view from the current state.

use crate::app::state::{
    App, lock_app, make_cat_rows, make_categories, make_course_cats, make_dated, make_meals,
    make_offstock, make_wishes,
};
use crate::domain::data::AppState;
use crate::domain::wishlist::{WishColumn, WishGrouping};
use crate::{AppWindow, RefreshFn, secrets};
use slint::ComponentHandle;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Views {
    pub stock: RefreshFn,
    pub courses: RefreshFn,
    pub meals: RefreshFn,
    pub sync: RefreshFn,
    all: [RefreshFn; 4],
}

impl Views {
    pub fn new(ui: &AppWindow, app_state: &Arc<Mutex<App>>) -> Self {
        let stock = stock(ui, app_state);
        let courses = courses(ui, app_state);
        let meals = meals(ui, app_state);
        let sync = sync(ui, app_state);
        let all = [stock.clone(), courses.clone(), meals.clone(), sync.clone()];
        Self {
            stock,
            courses,
            meals,
            sync,
            all,
        }
    }

    pub fn all(&self) -> &[RefreshFn] {
        &self.all
    }
}

fn set_wishes(ui: &AppWindow, state: &AppState) {
    ui.global::<crate::WishlistStore>().set_wishes(make_wishes(
        state,
        WishGrouping::from_index(ui.global::<crate::WishlistStore>().get_wish_group()),
        WishColumn::from_index(ui.global::<crate::WishlistStore>().get_wish_sort_col()),
        ui.global::<crate::WishlistStore>().get_wish_sort_desc(),
    ));
}

fn stock(ui: &AppWindow, app_state: &Arc<Mutex<App>>) -> RefreshFn {
    let ui_weak = ui.as_weak();
    let app = app_state.clone();
    Arc::new(move || {
        let Some(ui) = ui_weak.upgrade() else { return };
        let st = lock_app(&app);
        let search = ui
            .global::<crate::StockStore>()
            .get_stock_search()
            .to_string();
        let cats = make_categories(&st.state, &search, st.config.prefs.date_year_first);
        ui.global::<crate::StockStore>().set_categories(cats);
        ui.set_cat_rows(make_cat_rows(&st.state));
        set_wishes(&ui, &st.state);
        ui.global::<crate::ConfigStore>()
            .set_cfg_tolerance_str(st.state.default_tolerance.value.to_string().into());
        ui.global::<crate::ConfigStore>()
            .set_cfg_tolerance_unit(st.state.default_tolerance.unit_index());
        ui.global::<crate::StockStore>()
            .set_stat_total(st.state.stock.len() as i32);
        ui.global::<crate::StockStore>()
            .set_stat_ok(st.state.stock.iter().filter(|i| i.qty >= i.obj).count() as i32);
        ui.global::<crate::StockStore>().set_stat_low(
            st.state
                .stock
                .iter()
                .filter(|i| i.qty > 0 && i.qty < i.obj)
                .count() as i32,
        );
        ui.global::<crate::StockStore>().set_stat_empty(
            st.state
                .stock
                .iter()
                .filter(|i| i.qty <= 0 && i.obj > 0)
                .count() as i32,
        );
        let desc = ui.global::<crate::StockStore>().get_stock_sort() == 2;
        ui.global::<crate::StockStore>().set_stock_dated(make_dated(
            &st.state,
            &search,
            desc,
            st.config.prefs.date_year_first,
        ));
    })
}

fn courses(ui: &AppWindow, app_state: &Arc<Mutex<App>>) -> RefreshFn {
    let ui_weak = ui.as_weak();
    let app = app_state.clone();
    Arc::new(move || {
        let Some(ui) = ui_weak.upgrade() else { return };
        let st = lock_app(&app);
        let search = ui
            .global::<crate::CoursesStore>()
            .get_course_search()
            .to_string();
        set_courses(&ui, &st, &search);
    })
}

fn set_courses(ui: &AppWindow, app: &App, search: &str) {
    let state = &app.state;
    let (cats, stock_total, stock_done, _) =
        make_course_cats(state, &app.config.active_profile, &app.bought, search);
    let (offstock, off_total, off_done) = make_offstock(state, search);
    let total = stock_total + off_total;
    ui.global::<crate::CoursesStore>().set_course_cats(cats);
    ui.global::<crate::CoursesStore>()
        .set_course_offstock(offstock);
    ui.global::<crate::CoursesStore>().set_course_total(total);
    ui.global::<crate::CoursesStore>()
        .set_course_done(stock_done + off_done);
    ui.global::<crate::CoursesStore>()
        .set_course_remaining(total - stock_done - off_done);
    ui.global::<crate::CoursesStore>()
        .set_courses_empty(total == 0);
}

fn meals(ui: &AppWindow, app_state: &Arc<Mutex<App>>) -> RefreshFn {
    let ui_weak = ui.as_weak();
    let app = app_state.clone();
    Arc::new(move || {
        let Some(ui) = ui_weak.upgrade() else { return };
        let st = lock_app(&app);
        ui.global::<crate::MenuStore>()
            .set_meals(make_meals(&st.state.meals));
    })
}

fn sync(ui: &AppWindow, app_state: &Arc<Mutex<App>>) -> RefreshFn {
    let ui_weak = ui.as_weak();
    let app = app_state.clone();
    Arc::new(move || {
        let Some(ui) = ui_weak.upgrade() else { return };
        let st = lock_app(&app);
        ui.set_sync_state(st.sync_state_int());
        ui.set_sync_label(st.sync_label());
        ui.global::<crate::ConfigStore>()
            .set_keystore_warning(keystore_warning());
        crate::app::conflicts::show(&ui, &st);
    })
}

fn keystore_warning() -> slint::SharedString {
    if secrets::Vault::system().insecure() {
        format!("⚠️ {}", t!("keystore_missing")).into()
    } else {
        Default::default()
    }
}
