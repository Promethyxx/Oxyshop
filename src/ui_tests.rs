use crate::app::views::Views;
use std::sync::{Arc, Mutex};

use i_slint_backend_testing::{init_integration_test_with_system_time, init_no_event_loop};
use slint::ComponentHandle;

use crate::app::state::{App, lock_app};
use crate::domain::data::AppState;
use crate::domain::profiles::MAIN;
use crate::storage::{Config, load_local, save_local, sync_load, sync_profiles, sync_save};
use crate::test_dav::Server;
use crate::{AppWindow, wire};

type Outcome = Result<(), Box<dyn std::error::Error>>;

struct Screen {
    ui: AppWindow,
    app: Arc<Mutex<App>>,
}

fn folder() -> std::path::PathBuf {
    let dir = crate::storage::app_dir();
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn screen() -> Result<Screen, slint::PlatformError> {
    let dir = folder();
    init_no_event_loop();
    window(dir)
}

fn window(dir: std::path::PathBuf) -> Result<Screen, slint::PlatformError> {
    let config = Config {
        data_dir: dir.to_string_lossy().into_owned(),
        ..Config::default()
    };
    let app = Arc::new(Mutex::new(App {
        state: AppState::with_defaults(),
        config,
        dav_ok: false,
        uploads: crate::sync::upload::Uploader::default(),
        ctx_target: None,
        meal_target: -1,
        category_edit: String::new(),
        expiry_edit_key: String::new(),
        expiry_edit_lot: -1,
        bought: Default::default(),
        session_states: std::collections::HashMap::new(),
        conflicts: std::collections::HashMap::new(),
        opening: None,
        connecting: false,
    }));
    let ui = AppWindow::new()?;
    wire(&ui, &app, &Views::new(&ui, &app));
    Ok(Screen { ui, app })
}

impl Screen {
    fn row(&self, index: usize) -> crate::StockItem {
        let st = lock_app(&self.app);
        let item = st.state.stock.get(index);
        crate::StockItem {
            name: item.map(|i| i.name.as_str()).unwrap_or_default().into(),
            cat: item.map(|i| i.cat.as_str()).unwrap_or_default().into(),
            global_index: index as i32,
            ..Default::default()
        }
    }

    fn tick(&self, index: usize) -> crate::CourseItem {
        let row = self.row(index);
        crate::CourseItem {
            name: row.name,
            cat: row.cat,
            global_index: row.global_index,
            ..Default::default()
        }
    }

    fn add_item(&self, name: &str, qty: &str, target: &str) {
        self.ui
            .global::<crate::StockStore>()
            .invoke_stock_add("".into(), name.into());
        self.ui.set_item_modal_name(name.into());
        self.ui.set_item_modal_qty_str(qty.into());
        self.ui.set_item_modal_obj_str(target.into());
        self.ui.invoke_item_modal_confirm();
    }

    /// Name, quantity and target of every product.
    fn stock(&self) -> Vec<(String, i32, i32)> {
        let st = lock_app(&self.app);
        st.state
            .stock
            .iter()
            .map(|i| (i.name.clone(), i.qty, i.obj))
            .collect()
    }

    fn item(&self, name: &str, qty: i32, target: i32) -> Vec<(String, i32, i32)> {
        vec![(name.to_string(), qty, target)]
    }
}

#[test]
fn a_product_is_added_counted_edited_and_deleted() -> Outcome {
    let s = screen()?;
    s.add_item("  ", "1", "1");
    assert!(s.stock().is_empty());
    s.add_item("Milk", "2", "6");
    assert_eq!(s.stock(), s.item("Milk", 2, 6));

    s.ui.global::<crate::StockStore>()
        .invoke_stock_inc(s.row(0));
    s.ui.global::<crate::StockStore>()
        .invoke_stock_dec(s.row(0));
    s.ui.global::<crate::StockStore>()
        .invoke_stock_dec(s.row(0));
    assert_eq!(s.stock(), s.item("Milk", 1, 6));

    s.ui.global::<crate::StockStore>()
        .invoke_stock_qty_clicked(s.row(0));
    s.ui.set_qty_modal_value_str("4".into());
    s.ui.invoke_qty_modal_confirm();
    s.ui.global::<crate::StockStore>()
        .invoke_stock_obj_clicked(s.row(0));
    s.ui.set_obj_modal_value_str("8".into());
    s.ui.invoke_obj_modal_confirm();
    assert_eq!(s.stock(), s.item("Milk", 4, 8));

    s.ui.global::<crate::StockStore>()
        .invoke_stock_ctx_edit(s.row(0));
    s.ui.invoke_ctx_obj();
    s.ui.invoke_ctx_edit();
    s.ui.set_item_modal_name("Oat milk".into());
    s.ui.invoke_item_modal_confirm();
    assert_eq!(s.stock(), s.item("Oat milk", 4, 8));

    s.ui.invoke_item_modal_cancel();
    s.ui.invoke_obj_modal_cancel();
    s.ui.invoke_qty_modal_cancel();
    s.ui.invoke_ctx_close();
    s.ui.global::<crate::StockStore>()
        .invoke_stock_search_changed("oat".into());
    s.ui.invoke_ctx_delete();
    assert!(s.stock().is_empty());
    Ok(())
}

#[test]
fn ticking_the_shopping_list_fills_the_stock() -> Outcome {
    let s = screen()?;
    s.add_item("Rice", "1", "5");
    s.ui.global::<crate::CoursesStore>()
        .invoke_course_search_changed("ri".into());
    s.ui.global::<crate::CoursesStore>()
        .invoke_course_toggle(s.tick(0), true);
    assert_eq!(s.stock(), s.item("Rice", 5, 5));
    s.ui.global::<crate::CoursesStore>()
        .invoke_course_toggle(s.tick(9), true);
    s.ui.global::<crate::CoursesStore>().invoke_courses_reset();
    assert!(lock_app(&s.app).state.checked.is_empty());
    s.ui.invoke_data_reset();
    assert!(s.stock().is_empty());
    Ok(())
}

#[test]
fn an_off_stock_item_is_ticked_then_cleared() -> Outcome {
    let s = screen()?;
    let offstock = || lock_app(&s.app).state.offstock.clone();
    s.ui.global::<crate::CoursesStore>()
        .invoke_offstock_add("  ".into());
    s.ui.global::<crate::CoursesStore>()
        .invoke_offstock_add("Batteries".into());
    s.ui.global::<crate::CoursesStore>()
        .invoke_offstock_add("batteries".into());
    assert_eq!(offstock().len(), 1);
    s.ui.global::<crate::CoursesStore>()
        .invoke_offstock_toggle("Batteries".into(), true);
    assert_eq!(s.ui.global::<crate::CoursesStore>().get_course_done(), 1);
    assert_eq!(
        s.ui.global::<crate::CoursesStore>().get_course_remaining(),
        0
    );
    s.ui.global::<crate::CoursesStore>()
        .invoke_offstock_add("Batteries".into());
    assert!(!offstock()[0].done);
    s.ui.global::<crate::CoursesStore>()
        .invoke_offstock_toggle("Batteries".into(), true);
    s.ui.global::<crate::CoursesStore>().invoke_offstock_clear();
    assert!(offstock().is_empty());
    assert!(s.stock().is_empty());
    Ok(())
}

#[test]
fn meals_are_added_edited_and_removed() -> Outcome {
    let s = screen()?;
    s.ui.global::<crate::MenuStore>().invoke_meal_add();
    s.ui.invoke_meal_modal_confirm();
    s.ui.set_meal_modal_label("Lunch".into());
    s.ui.set_meal_modal_content("Soup".into());
    s.ui.invoke_meal_modal_confirm();
    s.ui.global::<crate::MenuStore>().invoke_meal_edit_open(0);
    s.ui.set_meal_modal_label("Dinner".into());
    s.ui.invoke_meal_modal_confirm();
    {
        let st = lock_app(&s.app);
        assert_eq!(st.state.meals.len(), 1);
        assert_eq!(
            st.state.meals.first().map(|m| m.label.as_str()),
            Some("Dinner")
        );
    }
    s.ui.invoke_meal_modal_cancel();
    s.ui.invoke_meal_delete(0);
    assert!(lock_app(&s.app).state.meals.is_empty());
    Ok(())
}

#[test]
fn expiry_dates_are_added_changed_and_taken_out() -> Outcome {
    let s = screen()?;
    s.add_item("Yogurt", "4", "6");
    let lots = || {
        let st = lock_app(&s.app);
        st.state
            .expiry
            .iter()
            .flat_map(|e| e.lots.iter().map(|l| (l.qty, l.date.clone())))
            .collect::<Vec<_>>()
    };
    s.ui.global::<crate::StockStore>()
        .invoke_stock_open(s.row(0));
    s.ui.set_lot_modal_qty_str("0".into());
    s.ui.set_lot_modal_date_str("31.12.2030".into());
    s.ui.invoke_lot_modal_confirm();
    s.ui.set_lot_modal_qty_str("2".into());
    s.ui.set_lot_modal_date_str("nonsense".into());
    s.ui.invoke_lot_modal_confirm();
    assert!(lots().is_empty());
    s.ui.set_lot_modal_date_str("31.12.2030".into());
    s.ui.invoke_lot_modal_confirm();
    assert!(lots().contains(&(2, Some("2030-12-31".into()))));

    s.ui.global::<crate::StockStore>()
        .invoke_stock_open(s.row(0));
    s.ui.invoke_dates_edit(0);
    s.ui.set_lot_modal_qty_str("3".into());
    s.ui.invoke_lot_modal_confirm();
    assert!(lots().contains(&(3, Some("2030-12-31".into()))));

    s.ui.invoke_dates_edit(0);
    s.ui.invoke_lot_modal_retire();
    assert_eq!(s.stock(), s.item("Yogurt", 1, 6));

    s.ui.global::<crate::StockStore>()
        .invoke_stock_open(s.row(0));
    s.ui.invoke_dates_add();
    s.ui.invoke_lot_modal_quick(0);
    s.ui.invoke_lot_modal_confirm();
    s.ui.invoke_dates_edit(0);
    s.ui.invoke_lot_modal_delete_lot();
    s.ui.invoke_lot_modal_cancel();
    s.ui.invoke_dates_close();
    Ok(())
}

#[test]
fn expired_products_leave_the_stock_when_asked_to() -> Outcome {
    let s = screen()?;
    s.add_item("Cream", "1", "2");
    s.ui.global::<crate::StockStore>()
        .invoke_stock_open(s.row(0));
    s.ui.set_lot_modal_qty_str("1".into());
    s.ui.set_lot_modal_date_str("01.01.2020".into());
    s.ui.invoke_lot_modal_confirm();
    s.ui.global::<crate::ConfigStore>()
        .invoke_cfg_set_auto_remove(true);
    assert_eq!(s.stock(), s.item("Cream", 0, 2));
    s.ui.global::<crate::ConfigStore>()
        .set_cfg_tolerance_str("3".into());
    s.ui.global::<crate::ConfigStore>()
        .invoke_cfg_save_tolerance();
    assert_eq!(lock_app(&s.app).state.default_tolerance.value, 3);
    Ok(())
}

#[test]
fn categories_are_created_renamed_and_deleted() -> Outcome {
    let s = screen()?;
    let has = |name: &str| {
        let st = lock_app(&s.app);
        st.state.categories.iter().any(|c| c.name == name)
    };
    s.ui.global::<crate::CategoryStore>().invoke_cat_add();
    s.ui.global::<crate::CategoryStore>().invoke_cat_confirm();
    s.ui.global::<crate::CategoryStore>()
        .set_cat_modal_name("Garden".into());
    s.ui.global::<crate::CategoryStore>().invoke_cat_confirm();
    assert!(has("Garden"));
    s.ui.global::<crate::CategoryStore>().invoke_cat_add();
    s.ui.global::<crate::CategoryStore>()
        .set_cat_modal_name("Garden".into());
    s.ui.global::<crate::CategoryStore>().invoke_cat_confirm();
    s.ui.global::<crate::CategoryStore>()
        .invoke_cat_edit("Garden".into());
    s.ui.global::<crate::CategoryStore>()
        .set_cat_modal_name("Shed".into());
    s.ui.global::<crate::CategoryStore>().invoke_cat_confirm();
    assert!(has("Shed") && !has("Garden"));
    s.ui.global::<crate::CategoryStore>()
        .invoke_cat_edit("Shed".into());
    s.ui.global::<crate::CategoryStore>()
        .invoke_cat_delete("".into());
    s.ui.global::<crate::CategoryStore>().invoke_cat_cancel();
    assert!(!has("Shed"));
    Ok(())
}

#[test]
fn a_wish_is_detailed_then_moved_to_the_stock() -> Outcome {
    let s = screen()?;
    let wishes = || lock_app(&s.app).state.wishlist.clone();
    s.ui.global::<crate::WishlistStore>().invoke_wish_add();
    s.ui.global::<crate::WishlistStore>()
        .set_wish_input("Kettle".into());
    s.ui.global::<crate::WishlistStore>().invoke_wish_add();
    s.ui.global::<crate::WishlistStore>()
        .set_wish_input("Kettle".into());
    s.ui.global::<crate::WishlistStore>().invoke_wish_add();
    assert_eq!(wishes(), ["Kettle"]);

    s.ui.global::<crate::WishlistStore>()
        .invoke_wish_open("Kettle".into());
    s.ui.global::<crate::WishlistStore>()
        .set_wish_modal_price("abc".into());
    s.ui.global::<crate::WishlistStore>().invoke_wish_save();
    s.ui.global::<crate::WishlistStore>()
        .set_wish_modal_price("39.90".into());
    s.ui.global::<crate::WishlistStore>()
        .set_wish_modal_shop("Shop".into());
    s.ui.global::<crate::WishlistStore>().invoke_wish_save();
    let details = lock_app(&s.app).state.wish_details("Kettle");
    assert_eq!(details.price_cents, Some(3990));
    s.ui.global::<crate::WishlistStore>()
        .invoke_wish_view_changed();

    s.ui.global::<crate::WishlistStore>()
        .invoke_wish_open("Kettle".into());
    s.ui.global::<crate::WishlistStore>()
        .invoke_wish_to_stock("Stock".into());
    assert!(wishes().is_empty());
    assert_eq!(s.stock().len(), 1);

    s.ui.global::<crate::WishlistStore>()
        .set_wish_input("Lamp".into());
    s.ui.global::<crate::WishlistStore>().invoke_wish_add();
    s.ui.global::<crate::WishlistStore>()
        .invoke_wish_open("Lamp".into());
    s.ui.global::<crate::WishlistStore>().invoke_wish_cancel();
    s.ui.global::<crate::WishlistStore>().invoke_wish_remove();
    assert!(wishes().is_empty());
    Ok(())
}

#[test]
fn each_profile_keeps_its_own_stock() -> Outcome {
    let s = screen()?;
    s.add_item("Milk", "1", "2");
    let main = lock_app(&s.app).config.active_profile.clone();
    s.ui.global::<crate::ConfigStore>()
        .invoke_profile_add(" ".into());
    s.ui.global::<crate::ConfigStore>()
        .invoke_profile_add("Cabin".into());
    assert!(s.stock().is_empty());
    let cabin = lock_app(&s.app).config.active_profile.clone();
    s.ui.global::<crate::ConfigStore>()
        .invoke_profile_add("Cabin".into());
    s.add_item("Wood", "3", "3");

    s.ui.global::<crate::ConfigStore>()
        .invoke_profile_use(main.as_str().into());
    assert_eq!(s.stock(), s.item("Milk", 1, 2));
    s.ui.global::<crate::ConfigStore>()
        .invoke_profile_rename(cabin.as_str().into(), "Chalet".into());
    s.ui.global::<crate::ConfigStore>()
        .invoke_profile_rename(cabin.as_str().into(), "".into());
    s.ui.global::<crate::ConfigStore>()
        .invoke_profiles_relabel();
    {
        let st = lock_app(&s.app);
        assert!(st.config.live_profiles().any(|p| p.name == "Chalet"));
    }
    s.ui.invoke_profile_delete(main.as_str().into());
    s.ui.invoke_profile_delete(cabin.as_str().into());
    assert_eq!(lock_app(&s.app).config.live_profiles().count(), 1);
    Ok(())
}

#[test]
fn settings_are_kept() -> Outcome {
    let s = screen()?;
    s.ui.global::<crate::ConfigStore>().invoke_set_language(1);
    s.ui.global::<crate::ConfigStore>()
        .invoke_cfg_set_backup_local(true);
    s.ui.global::<crate::ConfigStore>()
        .invoke_cfg_set_backup_webdav(false);
    for tab in 0..5 {
        s.ui.global::<crate::ConfigStore>()
            .invoke_cfg_set_tab(tab, false);
    }
    s.ui.global::<crate::ConfigStore>()
        .invoke_cfg_set_notify(false);
    s.ui.global::<crate::ConfigStore>()
        .invoke_cfg_step_notify(0, 100);
    s.ui.global::<crate::ConfigStore>()
        .invoke_cfg_step_notify(1, -10);
    s.ui.global::<crate::ConfigStore>().invoke_cfg_test_notify();
    s.ui.global::<crate::ConfigStore>().invoke_extra_add();
    s.ui.global::<crate::ConfigStore>()
        .invoke_extra_edit(0, 0, "https://example.com".into());
    s.ui.global::<crate::ConfigStore>()
        .invoke_extra_edit(0, 1, "u".into());
    s.ui.global::<crate::ConfigStore>()
        .invoke_extra_edit(0, 2, "p".into());
    s.ui.global::<crate::ConfigStore>()
        .invoke_extra_edit(7, 0, "x".into());
    s.ui.global::<crate::ConfigStore>().invoke_extra_save();
    s.ui.global::<crate::ConfigStore>().invoke_extra_test(9);
    {
        let st = lock_app(&s.app);
        assert_eq!(
            (st.config.prefs.notify_days, st.config.prefs.notify_hour),
            (60, 23)
        );
        assert!(!st.config.prefs.backup_webdav && !st.config.prefs.tab_stock);
        assert_eq!(st.config.servers.extra.len(), 1);
    }
    s.ui.global::<crate::ConfigStore>().invoke_extra_remove(0);
    s.ui.global::<crate::ConfigStore>()
        .set_cfg_url("http://example.com".into());
    s.ui.global::<crate::ConfigStore>().set_cfg_user("u".into());
    s.ui.global::<crate::ConfigStore>().set_cfg_pass("p".into());
    s.ui.global::<crate::ConfigStore>().invoke_cfg_save();
    s.ui.global::<crate::ConfigStore>().invoke_cfg_clear();
    let st = lock_app(&s.app);
    assert!(st.config.servers.url.is_empty() && st.config.servers.extra.is_empty());
    Ok(())
}

fn server_config(server: &Server) -> Config {
    Config {
        servers: crate::storage::Servers {
            url: server.url.clone(),
            user: "u".into(),
            pass: "p".into(),
            ..Default::default()
        },
        data_dir: folder().to_string_lossy().into_owned(),
        ..Config::default()
    }
}

#[test]
fn what_is_saved_on_the_server_is_loaded_back() -> Outcome {
    let server = Server::start()?;
    let cfg = server_config(&server);
    assert!(sync_load(&cfg).is_err());
    let mut state = AppState::with_defaults();
    state.wish_add("Kettle");
    sync_save(&cfg, &state)?;
    assert_eq!(sync_load(&cfg)?.0.wishlist, ["Kettle"]);
    crate::storage::dav_test(&cfg.primary())?;

    server.store().refuse = Some(500);
    assert!(sync_save(&cfg, &state).is_err());
    assert!(sync_load(&cfg).is_err());
    assert!(crate::storage::dav_test(&cfg.primary()).is_err());
    Ok(())
}

#[test]
fn the_profile_list_is_shared_through_the_server() -> Outcome {
    let server = Server::start()?;
    let mut cfg = server_config(&server);
    cfg.normalize_profiles();
    let mut state = AppState::with_defaults();
    state.wish_add("Kettle");
    save_local(&cfg, &state)?;
    cfg.profiles.push(crate::domain::profiles::Profile {
        slug: "cabin".into(),
        name: "Cabin".into(),
        updated: 10,
        deleted: false,
    });
    save_local(&cfg.for_profile("cabin"), &state)?;
    let merged = sync_profiles(&cfg, false)?;
    assert!(merged.iter().any(|p| p.slug == "cabin"));

    let other = server_config(&server);
    let found = sync_profiles(&other, true)?;
    assert!(found.iter().any(|p| p.name == "Cabin"));
    assert!(load_local(&other).is_none());
    assert_eq!(
        sync_load(&other.for_profile("cabin"))?.0.wishlist,
        ["Kettle"]
    );

    server.store().refuse = Some(500);
    assert!(sync_profiles(&cfg, false).is_err());
    Ok(())
}

#[test]
fn a_saved_server_receives_the_stock() -> Outcome {
    let server = Server::start()?;
    let s = screen()?;
    s.ui.global::<crate::ConfigStore>()
        .set_cfg_url(server.url.as_str().into());
    s.ui.global::<crate::ConfigStore>().set_cfg_user("u".into());
    s.ui.global::<crate::ConfigStore>().set_cfg_pass("p".into());
    s.ui.global::<crate::ConfigStore>().invoke_cfg_save();
    s.add_item("Milk", "1", "2");
    for _ in 0..100 {
        if server.store().files.keys().any(|p| p.ends_with(".json")) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err("nothing reached the server".into())
}

/// Runs the event loop until the condition holds.
fn wait_for(what: &str, done: impl Fn() -> bool + 'static) -> Outcome {
    let done = std::rc::Rc::new(done);
    let check = done.clone();
    let start = std::time::Instant::now();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(10),
        move || {
            if check() || start.elapsed().as_secs() > 20 {
                let _ = slint::quit_event_loop();
            }
        },
    );
    slint::run_event_loop()?;
    if done() {
        Ok(())
    } else {
        Err(format!("still waiting for {what}").into())
    }
}

fn toast_starts(ui: &AppWindow, start: &'static str) -> Outcome {
    let weak = ui.as_weak();
    wait_for(start, move || {
        weak.upgrade()
            .is_some_and(|ui| ui.get_toast_show() && ui.get_toast_msg().starts_with(start))
    })?;
    ui.set_toast_show(false);
    Ok(())
}

impl Screen {
    fn connect(&self, server: &Server) {
        self.ui
            .global::<crate::ConfigStore>()
            .set_cfg_url(server.url.as_str().into());
        self.ui
            .global::<crate::ConfigStore>()
            .set_cfg_user("u".into());
        self.ui
            .global::<crate::ConfigStore>()
            .set_cfg_pass("p".into());
        self.ui.global::<crate::ConfigStore>().invoke_cfg_save();
    }

    fn resync(&self) {
        crate::app::profiles::resync(&self.ui, &self.app, &[]);
    }

    fn slug_of(&self, name: &str) -> Option<String> {
        let st = lock_app(&self.app);
        st.config
            .live_profiles()
            .find(|p| p.name == name)
            .map(|p| p.slug.clone())
    }
}

fn remote_holds(server: &Server, text: &str) -> bool {
    server
        .store()
        .files
        .values()
        .any(|(body, _)| body.contains(text))
}

fn until(what: &str, done: impl Fn() -> bool) -> Outcome {
    for _ in 0..400 {
        if done() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    Err(format!("still waiting for {what}").into())
}

/// Only one test per process can own an event loop, so everything that answers
/// from a background thread is checked here.
#[test]
fn two_devices_share_their_profiles_through_a_server() -> Outcome {
    let server = Server::start()?;
    let base = folder();
    init_integration_test_with_system_time();
    let first = window(base.join("first"))?;
    let second = window(base.join("second"))?;

    first
        .ui
        .global::<crate::ConfigStore>()
        .set_cfg_url(server.url.as_str().into());
    first
        .ui
        .global::<crate::ConfigStore>()
        .set_cfg_user("u".into());
    first
        .ui
        .global::<crate::ConfigStore>()
        .set_cfg_pass("p".into());
    first.ui.global::<crate::ConfigStore>().invoke_cfg_test();
    toast_starts(&first.ui, "✅")?;
    server.store().refuse = Some(500);
    first.ui.global::<crate::ConfigStore>().invoke_cfg_test();
    toast_starts(&first.ui, "⚠️")?;
    first.ui.global::<crate::ConfigStore>().invoke_extra_add();
    first
        .ui
        .global::<crate::ConfigStore>()
        .invoke_extra_edit(0, 0, server.url.as_str().into());
    first
        .ui
        .global::<crate::ConfigStore>()
        .invoke_extra_edit(0, 1, "u".into());
    first
        .ui
        .global::<crate::ConfigStore>()
        .invoke_extra_edit(0, 2, "p".into());
    first.ui.global::<crate::ConfigStore>().invoke_extra_test(0);
    toast_starts(&first.ui, "⚠️")?;
    server.store().refuse = None;
    first.ui.global::<crate::ConfigStore>().invoke_extra_test(0);
    toast_starts(&first.ui, "✅")?;
    first
        .ui
        .global::<crate::ConfigStore>()
        .invoke_extra_remove(0);

    first.add_item("Milk", "1", "2");
    first
        .ui
        .global::<crate::ConfigStore>()
        .invoke_profile_add("Cabin".into());
    first.add_item("Wood", "3", "3");
    until("the cabin on the server", || remote_holds(&server, "Wood"))?;
    first.resync();
    until("the profile list", || remote_holds(&server, "Cabin"))?;

    second.connect(&server);
    second.resync();
    let app = second.app.clone();
    wait_for("the cabin on the second device", move || {
        lock_app(&app)
            .config
            .live_profiles()
            .any(|p| p.name == "Cabin")
    })?;
    let cabin = second.slug_of("Cabin").ok_or("no cabin")?;
    second
        .ui
        .global::<crate::ConfigStore>()
        .invoke_profile_use(cabin.as_str().into());
    let app = second.app.clone();
    wait_for("the cabin stock", move || {
        lock_app(&app).state.stock.iter().any(|i| i.name == "Wood")
    })?;

    second
        .ui
        .global::<crate::ConfigStore>()
        .invoke_profile_add("Boat".into());
    let boat = second.slug_of("Boat").ok_or("no boat")?;
    until("the boat on the server", || remote_holds(&server, "Boat"))?;
    first.resync();
    let app = first.app.clone();
    wait_for("the boat on the first device", move || {
        lock_app(&app)
            .config
            .live_profiles()
            .any(|p| p.name == "Boat")
    })?;
    server.store().refuse = Some(500);
    first
        .ui
        .global::<crate::ConfigStore>()
        .invoke_profile_use(boat.as_str().into());
    toast_starts(&first.ui, "⚠️")?;
    first.resync();
    server.store().refuse = None;

    second
        .ui
        .global::<crate::ConfigStore>()
        .invoke_profile_use(cabin.as_str().into());
    first
        .ui
        .global::<crate::ConfigStore>()
        .invoke_profile_use(MAIN.into());
    // Profile changes are dated to the second, and a tie goes to the server.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    first.ui.invoke_profile_delete(cabin.as_str().into());
    first.resync();
    until("the deletion on the server", || {
        remote_holds(&server, "\"deleted\": true") || remote_holds(&server, "\"deleted\":true")
    })?;
    second.resync();
    let app = second.app.clone();
    wait_for("the second device to leave the cabin", move || {
        lock_app(&app).config.active_profile != cabin
    })?;

    let mut config = lock_app(&second.app).config.clone();
    config.profiles.clear();
    config.normalize_profiles();
    let listed = sync_profiles(&config, true)?;
    assert!(listed.iter().any(|p| !p.deleted && p.name == "Boat"));
    Ok(())
}

#[test]
fn closing_the_window_leaves_a_backup() -> Outcome {
    let server = Server::start()?;
    let s = screen()?;
    s.connect(&server);
    s.add_item("Milk", "1", "2");
    s.ui.global::<crate::ConfigStore>()
        .invoke_cfg_set_backup_webdav(true);
    s.ui.global::<crate::ConfigStore>()
        .invoke_cfg_set_backup_local(true);
    s.ui.global::<crate::ConfigStore>()
        .invoke_cfg_set_data_dir(folder().to_string_lossy().as_ref().into());
    s.ui.window()
        .dispatch_event_with_result(slint::platform::WindowEvent::CloseRequested)?;
    until("the backup", || {
        server.store().files.keys().any(|p| p.contains("backup/"))
    })
}

#[test]
fn names_already_used_and_the_active_profile_are_refused() -> Outcome {
    let s = screen()?;
    s.ui.global::<crate::ConfigStore>()
        .invoke_profile_add("Cabin".into());
    let cabin = s.slug_of("Cabin").ok_or("no cabin")?;
    s.ui.global::<crate::ConfigStore>()
        .invoke_profile_use(MAIN.into());
    s.ui.global::<crate::ConfigStore>()
        .invoke_profile_add("Boat".into());
    let boat = s.slug_of("Boat").ok_or("no boat")?;
    s.ui.global::<crate::ConfigStore>()
        .invoke_profile_rename(boat.as_str().into(), "Cabin".into());
    s.ui.global::<crate::ConfigStore>()
        .invoke_profile_rename(boat.as_str().into(), "Boat".into());
    s.ui.global::<crate::ConfigStore>()
        .invoke_profile_rename("nothing".into(), "Other".into());
    s.ui.invoke_profile_delete(boat.as_str().into());
    s.ui.invoke_profile_delete("nothing".into());
    s.ui.global::<crate::ConfigStore>()
        .invoke_profile_use(boat.as_str().into());
    assert_eq!(s.slug_of("Boat"), Some(boat));
    assert_eq!(s.slug_of("Cabin"), Some(cabin));
    s.ui.global::<crate::ConfigStore>().invoke_cfg_test();
    s.ui.global::<crate::ConfigStore>().invoke_extra_test(0);
    assert!(s.ui.get_toast_msg().starts_with("⚠️"));
    Ok(())
}

#[test]
fn the_newest_server_wins_and_damaged_files_are_reported() -> Outcome {
    let old = Server::start()?;
    let new = Server::start()?;
    let mut cfg = server_config(&old);
    let mut state = AppState::with_defaults();
    state.wish_add("Old");
    sync_save(&cfg, &state)?;
    std::thread::sleep(std::time::Duration::from_millis(1100));
    state.wish_add("New");
    sync_save(&server_config(&new), &state)?;
    cfg.servers.extra.push(crate::storage::DavAccount {
        url: new.url.clone(),
        user: "u".into(),
        pass: "p".into(),
    });
    assert_eq!(sync_load(&cfg)?.0.wishlist.len(), 2);

    for server in [&old, &new] {
        let paths: Vec<String> = server.store().files.keys().cloned().collect();
        for path in paths {
            server.store().put(&path, "damaged");
        }
    }
    assert!(sync_load(&cfg).is_err());
    let index = crate::domain::profiles::INDEX_FILE;
    let paths: Vec<String> = old.store().files.keys().cloned().collect();
    let folder = paths
        .first()
        .and_then(|p| p.rsplit_once('/'))
        .map(|(dir, _)| dir.to_string())
        .ok_or("no folder")?;
    for server in [&old, &new] {
        server.store().put(&format!("{folder}/{index}"), "damaged");
    }
    assert!(sync_profiles(&cfg, false).is_err());
    Ok(())
}

#[test]
fn a_failed_upload_drops_the_badge_and_is_told_once() -> Outcome {
    let screen = screen()?;
    let mut st = lock_app(&screen.app);
    st.config.servers.url = "https://example.invalid/dav".into();
    st.config.servers.user = "u".into();
    st.config.servers.pass = "p".into();
    assert_eq!(st.synced(Ok(())), None);
    assert_eq!(st.sync_state_int(), 1);
    assert_eq!(st.synced(Err("down".into())).as_deref(), Some("down"));
    assert_eq!(st.sync_state_int(), 2);
    assert_eq!(st.synced(Err("down".into())), None);
    assert_eq!(st.synced(Ok(())), None);
    assert_eq!(st.sync_state_int(), 1);
    Ok(())
}

#[test]
fn two_devices_keep_each_others_changes_and_choose_on_conflicts() -> Outcome {
    let server = Server::start()?;
    let phone = server_config(&server);
    let laptop = Config {
        data_dir: std::path::Path::new(&phone.data_dir)
            .join("laptop")
            .to_string_lossy()
            .into_owned(),
        ..phone.clone()
    };
    let mut first = AppState::with_defaults();
    first.wish_add("Kettle");
    sync_save(&phone, &first)?;
    sync_load(&laptop)?;

    // Changed on the laptop while the phone was offline
    let mut theirs = first.clone();
    theirs.wish_add("Lamp");
    theirs.default_tolerance.value = 3;
    sync_save(&laptop, &theirs)?;
    let mut mine = first.clone();
    mine.wish_add("Rug");
    mine.default_tolerance.value = 5;
    save_local(&phone, &mine)?;

    let (merged, conflicts) = sync_load(&phone)?;
    assert_eq!(merged.wishlist, ["Kettle", "Lamp", "Rug"]);
    assert_eq!(merged.default_tolerance.value, 5);
    assert_eq!(conflicts.len(), 1);
    let (again, unsettled) = sync_load(&laptop)?;
    assert_eq!(again.wishlist, merged.wishlist);
    assert_eq!(again.default_tolerance.value, 3);
    assert!(unsettled.is_empty());

    crate::storage::settle_reference(&phone, &conflicts[0]);
    let (settled, left) = sync_load(&phone)?;
    assert_eq!(settled.default_tolerance.value, 5);
    assert!(left.is_empty());
    assert_eq!(sync_load(&laptop)?.0.default_tolerance.value, 5);
    Ok(())
}

#[test]
fn an_upload_merges_and_the_conflict_is_settled_from_the_screen() -> Outcome {
    let screen = screen()?;
    let server = Server::start()?;
    let (cfg, other) = {
        let mut st = lock_app(&screen.app);
        st.config.servers.url = server.url.clone();
        st.config.servers.user = "u".into();
        st.config.servers.pass = "p".into();
        let mut other = st.config.clone();
        other.data_dir = std::path::Path::new(&st.config.data_dir)
            .join("other")
            .to_string_lossy()
            .into_owned();
        (st.config.clone(), other)
    };
    screen.add_item("Rice", "1", "5");
    lock_app(&screen.app).uploads.flush();
    let start = lock_app(&screen.app).state.clone();
    sync_save(&cfg, &start)?;

    let (mut theirs, _) = sync_load(&other)?;
    theirs.stock[0].qty = 4;
    theirs.wish_add("Lamp");
    sync_save(&other, &theirs)?;
    lock_app(&screen.app).state.stock[0].qty = 2;

    assert!(crate::app::state::exchange(&screen.app, &cfg)?);
    assert_eq!(screen.stock(), [("Rice".to_string(), 2, 5)]);
    assert_eq!(lock_app(&screen.app).state.wishlist, ["Lamp"]);
    assert_eq!(lock_app(&screen.app).pending_conflicts().len(), 1);
    {
        let st = lock_app(&screen.app);
        crate::app::conflicts::show(&screen.ui, &st);
    }
    assert!(screen.ui.get_conflicts_open());

    screen.ui.invoke_conflict_settle(0, true);
    assert_eq!(screen.stock(), [("Rice".to_string(), 4, 5)]);
    assert_eq!(screen.ui.get_conflict_count(), 0);
    Ok(())
}

#[test]
fn what_is_typed_before_the_servers_answer_is_kept() -> Outcome {
    let screen = screen()?;
    let server = Server::start()?;
    let (cfg, other) = {
        let mut st = lock_app(&screen.app);
        st.config.servers.url = server.url.clone();
        st.config.servers.user = "u".into();
        st.config.servers.pass = "p".into();
        let mut other = st.config.clone();
        other.data_dir = std::path::Path::new(&st.config.data_dir)
            .join("other")
            .to_string_lossy()
            .into_owned();
        (st.config.clone(), other)
    };
    let mut theirs = AppState::with_defaults();
    theirs.wish_add("Lamp");
    sync_save(&other, &theirs)?;

    // Never synchronised, starting while the server is down
    {
        let mut st = lock_app(&screen.app);
        st.state.wish_add("Old");
        st.opening = Some((st.config.active_profile.clone(), st.state.clone()));
        st.state.wish_add("Rug");
    }
    server.store().refuse = Some(500);
    assert!(crate::app::state::exchange(&screen.app, &cfg).is_err());

    server.store().refuse = None;
    assert!(crate::app::state::exchange(&screen.app, &cfg)?);
    let st = lock_app(&screen.app);
    assert_eq!(st.state.wishlist, ["Lamp", "Rug"]);
    assert!(st.opening.is_none());
    drop(st);
    assert_eq!(sync_load(&other)?.0.wishlist, ["Lamp", "Rug"]);
    Ok(())
}

#[test]
fn what_an_import_replaces_is_backed_up_first() -> Outcome {
    let screen = screen()?;
    screen.add_item("Rice", "1", "5");
    let dir = std::path::PathBuf::from(lock_app(&screen.app).config.data_dir.clone());
    let file = dir.join("incoming.json");
    std::fs::write(&file, serde_json::to_string(&AppState::with_defaults())?)?;
    crate::app::config::import_file(&screen.app, &file, None)?;
    assert!(screen.stock().is_empty());
    let kept = std::fs::read_dir(dir.join("backup"))?
        .flatten()
        .any(|e| std::fs::read_to_string(e.path()).is_ok_and(|t| t.contains("Rice")));
    assert!(kept);
    Ok(())
}

#[test]
fn a_product_is_listed_once_per_category() -> Outcome {
    let screen = screen()?;
    screen.add_item("Rice", "1", "5");
    screen.add_item(" rice ", "2", "5");
    assert_eq!(screen.stock().len(), 1);
    Ok(())
}

#[test]
fn a_product_ticked_by_mistake_can_be_unticked() -> Outcome {
    let screen = screen()?;
    screen.add_item("Rice", "1", "5");
    screen
        .ui
        .global::<crate::CoursesStore>()
        .invoke_course_toggle(screen.tick(0), true);
    assert_eq!(screen.stock(), screen.item("Rice", 5, 5));
    assert_eq!(
        screen.ui.global::<crate::CoursesStore>().get_course_done(),
        1
    );
    screen
        .ui
        .global::<crate::CoursesStore>()
        .invoke_course_toggle(screen.tick(0), false);
    assert_eq!(screen.stock(), screen.item("Rice", 1, 5));
    assert_eq!(
        screen.ui.global::<crate::CoursesStore>().get_course_done(),
        0
    );
    Ok(())
}

#[test]
fn old_backups_leave_the_server_and_a_failure_is_remembered() -> Outcome {
    let server = Server::start()?;
    let cfg = server_config(&server);
    let dir = "/oxyshop/backup/";
    for day in 0..40 {
        server
            .store()
            .put(&format!("{dir}oxyshop_2020-01-01_{day:06}.json"), "{}");
    }
    crate::storage::backup_on_exit(&cfg, &AppState::with_defaults());
    assert_eq!(
        server
            .store()
            .files
            .keys()
            .filter(|p| p.starts_with(dir))
            .count(),
        30
    );
    assert!(!crate::storage::take_failed_backup(&cfg));
    server.store().refuse = Some(503);
    crate::storage::backup_on_exit(&cfg, &AppState::with_defaults());
    assert!(crate::storage::take_failed_backup(&cfg));
    Ok(())
}
