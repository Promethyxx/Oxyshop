use crate::app::state::{App, commit, lock_app, make_lots};
use crate::app::views::Views;
use crate::domain::data::Tolerance;
use crate::domain::expiry;
use crate::domain::stock::Product;
use crate::storage::backup_local_fn;
use crate::{AppWindow, RefreshFn, ToastFn};
use slint::ComponentHandle;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const CHECK_EVERY: Duration = Duration::from_secs(600);
const REPORT_FOR: Duration = Duration::from_secs(6);
const REPORT_MAX: usize = 5;

/// Take expired products out of the stock, if the user enabled it.
pub fn remove_expired(ui: &AppWindow, app: &Arc<Mutex<App>>, rs: &RefreshFn, rc: &RefreshFn) {
    if ui.get_dates_active() || ui.get_lot_modal_active() {
        return;
    }
    let mut st = lock_app(app);
    let sync_configured = st.config.sync_configured();
    if !st.config.prefs.auto_remove_expired || (sync_configured && !st.dav_ok) {
        return;
    }
    let before = st.state.clone();
    let removed = st.state.expiry_remove_expired(expiry::today());
    if removed.is_empty() {
        return;
    }
    backup_local_fn(&st.config, &before);
    st.save();
    drop(st);
    rs();
    rc();
    report(ui, &removed);
}

fn report(ui: &AppWindow, removed: &[(String, i32)]) {
    let mut lines: Vec<String> = removed
        .iter()
        .take(REPORT_MAX)
        .map(|(name, qty)| format!("{qty} × {name}"))
        .collect();
    if removed.len() > REPORT_MAX {
        lines.push(format!("+{}", removed.len() - REPORT_MAX));
    }
    let title = t!("expired_removed");
    ui.set_toast_msg(format!("⏳ {title} :\n{}", lines.join("\n")).into());
    ui.set_toast_show(true);
    let ui_weak = ui.as_weak();
    slint::Timer::single_shot(REPORT_FOR, move || {
        if let Some(ui) = ui_weak.upgrade() {
            ui.set_toast_show(false);
        }
    });
}

fn setup_auto_removal(
    ui: &AppWindow,
    app_state: &Arc<Mutex<App>>,
    rs: &RefreshFn,
    rc: &RefreshFn,
    toast: &ToastFn,
) {
    let check: Arc<dyn Fn()> = {
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let rs = rs.clone();
        let rc = rc.clone();
        Arc::new(move || {
            if let Some(ui) = ui_weak.upgrade() {
                remove_expired(&ui, &app, &rs, &rc);
            }
        })
    };

    ui.global::<crate::ConfigStore>().on_cfg_set_auto_remove({
        let app = app_state.clone();
        let check = check.clone();
        move |val| {
            let mut st = lock_app(&app);
            st.config.prefs.auto_remove_expired = val;
            crate::warn::save_settings(&st.config);
            drop(st);
            check();
        }
    });

    ui.global::<crate::ConfigStore>()
        .set_cfg_auto_remove(lock_app(app_state).config.prefs.auto_remove_expired);

    ui.global::<crate::ConfigStore>()
        .on_cfg_set_date_year_first({
            let app = app_state.clone();
            let rs = rs.clone();
            move |val| {
                let mut st = lock_app(&app);
                st.config.prefs.date_year_first = val;
                crate::warn::save_settings(&st.config);
                drop(st);
                rs();
            }
        });

    ui.global::<crate::ConfigStore>()
        .set_cfg_date_year_first(lock_app(app_state).config.prefs.date_year_first);

    ui.global::<crate::ConfigStore>().on_cfg_save_tolerance({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        let toast = toast.clone();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let tolerance = Tolerance::parse(
                &ui.global::<crate::ConfigStore>().get_cfg_tolerance_str(),
                ui.global::<crate::ConfigStore>().get_cfg_tolerance_unit(),
            )
            .unwrap_or_default();
            commit(&app, &[], |st| {
                st.state.default_tolerance = tolerance;
                Some(())
            });
            ui.global::<crate::ConfigStore>()
                .set_cfg_tolerance_str(tolerance.value.to_string().into());
            toast(&format!("✓ {}", t!("tolerance_saved")));
        }
    });

    slint::Timer::single_shot(Duration::from_millis(800), {
        let check = check.clone();
        move || check()
    });

    let timer = Box::leak(Box::new(slint::Timer::default()));
    timer.start(slint::TimerMode::Repeated, CHECK_EVERY, move || check());
}

fn open_add_lot(ui: &AppWindow, st: &mut App) {
    let key = st.expiry_edit_key.clone();
    let Some((cat, name)) = st.state.expiry_resolve_key(&key) else {
        return;
    };
    let qty = st
        .state
        .stock
        .iter()
        .find(|s| s.cat == cat && s.name == name)
        .map_or(0, |s| s.qty);
    let undated = (qty - st.state.expiry_dated(&cat, &name)).max(1);
    st.expiry_edit_lot = -1;
    ui.set_lot_modal_is_edit(false);
    ui.set_lot_modal_title(name.into());
    ui.set_lot_modal_qty_str(undated.to_string().into());
    ui.set_lot_modal_date_str("".into());
    ui.set_lot_modal_active(true);
}

pub fn setup(ui: &AppWindow, app_state: &Arc<Mutex<App>>, views: &Views, toast: &ToastFn) {
    let rs = &views.stock;
    let rc = &views.courses;
    setup_auto_removal(ui, app_state, rs, rc, toast);

    ui.global::<crate::StockStore>().on_stock_open({
        let app = app_state.clone();
        let ui_weak = ui.as_weak();
        move |opened| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let mut st = lock_app(&app);
            let index = st.state.stock_locate(&Product::from(&opened));
            let Some(item) = index.and_then(|i| st.state.stock.get(i)).cloned() else {
                return;
            };
            st.expiry_edit_key = crate::domain::data::AppState::checked_key(&item.cat, &item.name);
            if st.state.expiry_dated(&item.cat, &item.name) == 0 {
                open_add_lot(&ui, &mut st);
            } else {
                ui.set_dates_title(item.name.clone().into());
                ui.set_dates_lots(make_lots(&st.state, &item.cat, &item.name));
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
            let is_edit = ui.get_lot_modal_is_edit();
            let date_raw = ui.get_lot_modal_date_str().to_string();
            if !is_edit && date_raw.trim().is_empty() {
                ui.set_lot_modal_active(false);
                return;
            }

            let qty: i32 = ui.get_lot_modal_qty_str().trim().parse().unwrap_or(0);
            if qty < 1 {
                toast(&format!("⚠️ {}", t!("quantity_min")));
                return;
            }

            let Some(date) = expiry::parse_date(&date_raw, expiry::today()) else {
                toast(&format!("⚠️ {}", t!("invalid_date")));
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
            let name = ui.get_lot_modal_title().to_string();
            let taken = commit(&app, &[], |st| {
                let lot = usize::try_from(st.expiry_edit_lot).ok()?;
                let key = st.expiry_edit_key.clone();
                st.state
                    .expiry_retire(&key, lot, i32::MAX)
                    .filter(|taken| *taken > 0)
            });
            ui.set_lot_modal_active(false);
            if let Some(taken) = taken {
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
            let removed = commit(&app, &[], |st| {
                let lot = usize::try_from(st.expiry_edit_lot).ok()?;
                let key = st.expiry_edit_key.clone();
                st.state.expiry_delete_lot(&key, lot).then_some(())
            });
            ui.set_lot_modal_active(false);
            if removed.is_some() {
                toast(&format!("🗑️ {}", t!("date_deleted")));
            }
            rs();
        }
    });
}
