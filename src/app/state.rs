//! Shared application state (`App`) and conversion functions from domain
//! data to Slint models (make_categories, make_course_cats, ...).

use crate::domain::categories::display_name;
use crate::domain::data::{self, AppState};
use crate::domain::expiry;
use crate::domain::merge;
use crate::domain::stock::Product;
use crate::domain::wishlist::{WishColumn, WishGrouping, WishSection, format_price};
use crate::storage::{
    Config, SyncConflict, backup_local_fn, load_local, save_local, settle_reference, sync_read,
};
use crate::sync::cloud::Cloud;
use crate::sync::upload::Uploader;
use crate::{
    CatGroup, CatRow, CourseCat, CourseItem, ExpiryLotRow, MealSlot, OffStockItem, StockItem,
    WishRow,
};
use slint::{Color, ModelRc, SharedString, VecModel};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

pub struct App {
    pub state: AppState,
    pub config: Config,
    pub dav_ok: bool,
    pub uploads: Uploader,
    pub ctx_target: Option<Product>,
    pub meal_target: i32,
    pub category_edit: String,
    pub expiry_edit_key: String,
    pub expiry_edit_lot: i32,
    pub bought: Bought,
    pub session_states: HashMap<String, AppState>,
    /// What changed both here and on a server, by profile
    pub conflicts: HashMap<String, Vec<SyncConflict>>,
    /// A profile and what it held at startup, until the servers have been read
    pub opening: Option<(String, AppState)>,
    /// The first exchange is still running
    pub connecting: bool,
}

impl App {
    pub fn sync_state_int(&self) -> i32 {
        if self.dav_ok {
            1
        } else if self.config.sync_configured() {
            2
        } else {
            0
        }
    }

    pub fn sync_label(&self) -> SharedString {
        if self.dav_ok {
            let name = Cloud::ALL
                .into_iter()
                .filter(|_| !self.config.has_webdav())
                .find(|cloud| self.config.connected(*cloud))
                .map_or("WebDAV", Cloud::name);
            format!("☁️ {name}").into()
        } else if self.connecting {
            "☁️ …".into()
        } else if self.config.sync_configured() {
            format!("⚠️ {}", t!("disconnected")).into()
        } else {
            format!("💾 {}", t!("local_storage")).into()
        }
    }

    /// Records the outcome of an upload and returns the error to show, once per outage.
    pub fn synced(&mut self, result: Result<(), String>) -> Option<String> {
        let was_ok = self.dav_ok || self.connecting;
        self.connecting = false;
        self.dav_ok = result.is_ok() && self.config.sync_configured();
        result.err().filter(|_| was_ok)
    }

    pub fn pending_conflicts(&self) -> &[SyncConflict] {
        self.conflicts
            .get(&self.config.active_profile)
            .map_or(&[], Vec::as_slice)
    }

    /// Keeps what this device holds, or takes what the server holds.
    pub fn settle(&mut self, index: usize, from_server: bool) {
        let slug = self.config.active_profile.clone();
        let Some(list) = self.conflicts.get_mut(&slug) else {
            return;
        };
        if index >= list.len() {
            return;
        }
        let conflict = list.remove(index);
        settle_reference(&self.config, &conflict);
        if from_server {
            let change = &conflict.change;
            match merge::patch_state(&self.state, &change.path, change.remote.as_ref()) {
                Ok(state) => self.replace_state(state),
                Err(e) => report!("sync: {e}"),
            }
        }
        self.save();
    }

    /// Changes the data under the user, keeping the open meal dialog on the same entry.
    fn replace_state(&mut self, state: AppState) {
        let previous = std::mem::replace(&mut self.state, state);
        let meal = usize::try_from(self.meal_target)
            .ok()
            .and_then(|i| previous.meals.get(i));
        self.meal_target = meal
            .and_then(|old| {
                self.state
                    .meals
                    .iter()
                    .position(|m| m.time == old.time && m.label == old.label)
            })
            .map_or(-1, |i| i as i32);
    }

    pub fn reset_profile(&mut self) {
        backup_local_fn(&self.config, &self.state);
        self.state = AppState::with_defaults();
        self.save();
    }

    pub fn save(&mut self) {
        #[cfg(any(target_os = "android", target_os = "windows"))]
        crate::notify::write_snapshot(self);
        if let Err(e) = save_local(&self.config, &self.state) {
            report!("local save: {e}");
            crate::warn::user(format!("⚠️ {}", t!("save_failed", error = e.to_string())));
        }
        if self.config.sync_configured() {
            self.uploads.save(self.config.clone());
        }
    }
}

/// Applies `change` under the lock. When it returns `Some`, the data is saved and,
/// once the lock is released, the views are redrawn.
pub fn commit<T>(
    app: &Arc<Mutex<App>>,
    views: &[&crate::RefreshFn],
    change: impl FnOnce(&mut App) -> Option<T>,
) -> Option<T> {
    let mut st = lock_app(app);
    let done = change(&mut st)?;
    st.save();
    drop(st);
    for redraw in views {
        redraw();
    }
    Some(done)
}

/// Merges the data of one profile with the servers, on the upload thread.
/// `Ok(true)` when the active profile received changes.
pub fn exchange(app: &Mutex<App>, config: &Config) -> Result<bool, String> {
    let reading = sync_read(config)?;
    let slug = &config.active_profile;
    let mut changed = false;
    let merged = {
        let mut st = app.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // Deleted meanwhile
        if st
            .config
            .profiles
            .iter()
            .any(|p| &p.slug == slug && p.deleted)
        {
            return Ok(false);
        }
        let active = &st.config.active_profile == slug;
        let local = if active {
            Some(st.state.clone())
        } else {
            st.session_states
                .get(slug)
                .cloned()
                .or_else(|| load_local(config))
        };
        let Some(local) = local else {
            return Ok(false);
        };
        let seen = st
            .opening
            .as_ref()
            .filter(|(opened, _)| opened == slug)
            .map(|(_, state)| state.clone());
        let merged = reading.merge(config, Some(&local), seen.as_ref())?;
        if seen.is_some() && merged.complete() {
            st.opening = None;
        }
        let value = |s: &AppState| serde_json::to_value(s).map_err(|e| e.to_string());
        if value(&local)? != value(&merged.state)? {
            if merge::removes(&local, &merged.state) {
                backup_local_fn(config, &local);
            }
            save_local(config, &merged.state).map_err(|e| e.to_string())?;
            if active {
                st.replace_state(merged.state.clone());
                changed = true;
                #[cfg(any(target_os = "android", target_os = "windows"))]
                crate::notify::write_snapshot(&st);
            } else {
                st.session_states.insert(slug.clone(), merged.state.clone());
            }
        }
        if merged.complete() {
            st.conflicts.insert(slug.clone(), merged.conflicts.clone());
        }
        merged
    };
    merged.push(config)?;
    Ok(changed)
}

/// Locks the shared application mutex.
///
/// On a poisoned mutex (a thread panicked while holding it), the inner data
/// is recovered instead of cascading the panic: it is better to continue
/// with a potentially inconsistent state visible to the user than to
/// silently crash the whole application.
pub fn lock_app(app: &Arc<Mutex<App>>) -> MutexGuard<'_, App> {
    app.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

// ── Domain data → Slint models ────────────────────────────────────────────

pub fn hex_color(hex: &str) -> Color {
    let hex = hex.trim_start_matches('#');
    let r = u8::from_str_radix(hex.get(0..2).unwrap_or("80"), 16).unwrap_or(128);
    let g = u8::from_str_radix(hex.get(2..4).unwrap_or("80"), 16).unwrap_or(128);
    let b = u8::from_str_radix(hex.get(4..6).unwrap_or("80"), 16).unwrap_or(128);
    Color::from_rgb_u8(r, g, b)
}

pub fn make_categories(state: &AppState, search: &str, year_first: bool) -> ModelRc<CatGroup> {
    let today = expiry::today();
    let q = search.to_lowercase();
    let mut groups: Vec<CatGroup> = Vec::new();

    for cat in &state.categories {
        let mut items: Vec<(usize, &data::StockItem)> = state
            .stock
            .iter()
            .enumerate()
            .filter(|(_, i)| i.cat == cat.name && matches_search(i, &q))
            .collect();
        if items.is_empty() && !q.is_empty() {
            continue;
        }
        items.sort_by_key(|(_, i)| i.name.to_lowercase());
        let missing = items.iter().filter(|(_, i)| i.qty < i.obj).count() as i32;

        let slint_items: Vec<StockItem> = items
            .iter()
            .map(|(gi, item)| {
                let first = first_date(state, &item.cat, &item.name);
                StockItem {
                    name: item.name.clone().into(),
                    cat: item.cat.clone().into(),
                    qty: item.qty,
                    obj: item.obj,
                    global_index: *gi as i32,
                    expiry_text: first
                        .map(|d| expiry::to_short(d, year_first))
                        .unwrap_or_default()
                        .into(),
                    expiry_status: expiry::lot_status(first.map(|d| expiry::days_until(d, today))),
                }
            })
            .collect();

        groups.push(CatGroup {
            name: cat.name.clone().into(),
            label: display_name(&cat.name).into(),
            icon: cat.icon.clone().into(),
            color: hex_color(&cat.color),
            items: ModelRc::new(VecModel::from(slint_items)),
            missing,
        });
    }

    ModelRc::new(VecModel::from(groups))
}

fn first_date(state: &AppState, cat: &str, name: &str) -> Option<jiff::civil::Date> {
    let i = state.expiry_find(cat, name)?;
    state.expiry[i]
        .lots
        .iter()
        .filter_map(|l| l.date.as_deref().and_then(expiry::from_iso))
        .min()
}

fn matches_search(item: &data::StockItem, q: &str) -> bool {
    q.is_empty()
        || item.name.to_lowercase().contains(q)
        || display_name(&item.cat).to_lowercase().contains(q)
}

/// Quantity added by ticking a product, kept while the app runs so that it can be unticked.
pub type Bought = std::collections::HashMap<String, i32>;

pub fn bought_key(profile: &str, cat: &str, name: &str) -> String {
    format!("{profile}\u{1f}{}", AppState::checked_key(cat, name))
}

pub fn make_course_cats(
    state: &AppState,
    profile: &str,
    bought: &Bought,
    search: &str,
) -> (ModelRc<CourseCat>, i32, i32, i32) {
    let q = search.to_lowercase();
    let mut total = 0;
    let mut done = 0;
    let mut groups: Vec<CourseCat> = Vec::new();

    for cat in &state.categories {
        let items: Vec<CourseItem> = state
            .stock
            .iter()
            .enumerate()
            .filter(|(_, i)| i.cat == cat.name && i.obj > 0 && matches_search(i, &q))
            .filter_map(|(gi, item)| {
                let added = bought.get(&bought_key(profile, &item.cat, &item.name));
                let need = item.obj - item.qty;
                let (need, checked) = match added {
                    _ if need > 0 => (need, false),
                    Some(added) => (*added, true),
                    None => return None,
                };
                Some(CourseItem {
                    name: item.name.clone().into(),
                    cat: item.cat.clone().into(),
                    need,
                    global_index: gi as i32,
                    checked,
                })
            })
            .collect();
        done += items.iter().filter(|i| i.checked).count() as i32;
        if items.is_empty() {
            continue;
        }
        total += items.len() as i32;
        groups.push(CourseCat {
            name: cat.name.clone().into(),
            label: display_name(&cat.name).into(),
            icon: cat.icon.clone().into(),
            color: hex_color(&cat.color),
            items: ModelRc::new(VecModel::from(items)),
        });
    }

    (
        ModelRc::new(VecModel::from(groups)),
        total,
        done,
        total - done,
    )
}

/// Returns the matching off-stock items, their number and how many are ticked.
pub fn make_offstock(state: &AppState, search: &str) -> (ModelRc<OffStockItem>, i32, i32) {
    let q = search.to_lowercase();
    let rows: Vec<OffStockItem> = state
        .offstock
        .iter()
        .filter(|e| e.name.to_lowercase().contains(&q))
        .map(|e| OffStockItem {
            name: e.name.clone().into(),
            done: e.done,
        })
        .collect();
    let total = rows.len() as i32;
    let done = rows.iter().filter(|e| e.done).count() as i32;
    (ModelRc::new(VecModel::from(rows)), total, done)
}

pub fn make_wishes(
    state: &AppState,
    grouping: WishGrouping,
    column: WishColumn,
    desc: bool,
) -> ModelRc<WishRow> {
    let mut rows: Vec<WishRow> = Vec::new();
    for (section, wishes) in state.wish_sections(grouping, column, desc) {
        let title = match section {
            WishSection::All => None,
            WishSection::Style(Some(style)) => Some(style),
            WishSection::Style(None) => Some(t!("wish_no_style").into_owned()),
            WishSection::Urgency(Some(level)) => {
                Some(t!("wish_urgency", level = level).into_owned())
            }
            WishSection::Urgency(None) => Some(t!("wish_no_urgency").into_owned()),
        };
        if let Some(title) = title {
            rows.push(WishRow {
                is_section: true,
                section: title.into(),
                ..WishRow::default()
            });
        }
        for wish in wishes {
            let total = wish.total_cents();
            let details = wish.details;
            rows.push(WishRow {
                is_section: false,
                section: SharedString::default(),
                name: wish.name.into(),
                price: details
                    .price_cents
                    .map(format_price)
                    .unwrap_or_default()
                    .into(),
                qty: details.qty.to_string().into(),
                total: total.map(format_price).unwrap_or_default().into(),
                shop: details.shop.into(),
                style: details.style.into(),
                urgency: details
                    .urgency
                    .map(|u| u.to_string())
                    .unwrap_or_default()
                    .into(),
            });
        }
    }
    ModelRc::new(VecModel::from(rows))
}

pub fn make_cat_rows(state: &AppState) -> ModelRc<CatRow> {
    let rows: Vec<CatRow> = state
        .categories
        .iter()
        .map(|c| CatRow {
            name: c.name.clone().into(),
            label: display_name(&c.name).into(),
            icon: c.icon.clone().into(),
            color: hex_color(&c.color),
            count: state.category_count(&c.name) as i32,
        })
        .collect();
    ModelRc::new(VecModel::from(rows))
}

/// Products having a date, across all categories, ordered by their first expiry.
pub fn make_dated(
    state: &AppState,
    search: &str,
    desc: bool,
    year_first: bool,
) -> ModelRc<StockItem> {
    let today = expiry::today();
    let q = search.to_lowercase();
    let mut rows: Vec<(jiff::civil::Date, String, StockItem)> = Vec::new();
    for (gi, item) in state.stock.iter().enumerate() {
        if !q.is_empty()
            && !item.name.to_lowercase().contains(&q)
            && !display_name(&item.cat).to_lowercase().contains(&q)
        {
            continue;
        }
        let Some(first) = first_date(state, &item.cat, &item.name) else {
            continue;
        };
        let days = expiry::days_until(first, today);
        rows.push((
            first,
            item.name.to_lowercase(),
            StockItem {
                name: item.name.clone().into(),
                cat: item.cat.clone().into(),
                qty: item.qty,
                obj: item.obj,
                global_index: gi as i32,
                expiry_text: expiry::to_short(first, year_first).into(),
                expiry_status: expiry::lot_status(Some(days)),
            },
        ));
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    if desc {
        rows.reverse();
    }
    ModelRc::new(VecModel::from(
        rows.into_iter().map(|(_, _, r)| r).collect::<Vec<_>>(),
    ))
}

pub fn make_lots(state: &AppState, cat: &str, name: &str) -> ModelRc<ExpiryLotRow> {
    let today = expiry::today();
    let mut rows: Vec<(jiff::civil::Date, ExpiryLotRow)> = Vec::new();
    if let Some(i) = state.expiry_find(cat, name) {
        for (li, lot) in state.expiry[i].lots.iter().enumerate() {
            let Some(date) = lot.date.as_deref().and_then(expiry::from_iso) else {
                continue;
            };
            let days = expiry::days_until(date, today);
            rows.push((
                date,
                ExpiryLotRow {
                    lot_index: li as i32,
                    qty: lot.qty,
                    date_text: expiry::to_display(date).into(),
                    rel_text: expiry::rel_text(days, crate::i18n::locale()).into(),
                    status: expiry::lot_status(Some(days)),
                },
            ));
        }
    }
    rows.sort_by_key(|(d, _)| *d);
    ModelRc::new(VecModel::from(
        rows.into_iter().map(|(_, r)| r).collect::<Vec<_>>(),
    ))
}

pub fn make_meals(meals: &[data::MealEntry]) -> ModelRc<MealSlot> {
    let slots: Vec<MealSlot> = meals
        .iter()
        .enumerate()
        .map(|(i, m)| MealSlot {
            time: m.time.clone().into(),
            label: m.label.clone().into(),
            accent: hex_color(&m.accent),
            content: m.content.clone().into(),
            index: i as i32,
        })
        .collect();
    ModelRc::new(VecModel::from(slots))
}

impl App {
    /// The position of the product the stock dialogs are about.
    pub fn ctx_index(&self) -> Option<usize> {
        self.state.stock_locate(self.ctx_target.as_ref()?)
    }
}

impl From<&StockItem> for Product {
    fn from(item: &StockItem) -> Self {
        Self {
            cat: item.cat.to_string(),
            name: item.name.to_string(),
            hint: usize::try_from(item.global_index).unwrap_or_default(),
        }
    }
}

impl From<&CourseItem> for Product {
    fn from(item: &CourseItem) -> Self {
        Self {
            cat: item.cat.to_string(),
            name: item.name.to_string(),
            hint: usize::try_from(item.global_index).unwrap_or_default(),
        }
    }
}
