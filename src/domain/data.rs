use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockItem {
    pub name: String,
    pub cat: String,
    pub qty: i32,
    pub obj: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<Tolerance>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Tolerance {
    pub value: i32,
    pub unit: ToleranceUnit,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum ToleranceUnit {
    #[default]
    Day,
    Month,
    Year,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpiryLot {
    pub qty: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpiryItem {
    pub name: String,
    pub cat: String,
    #[serde(default)]
    pub lots: Vec<ExpiryLot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub name: String,
    pub icon: String,
    pub color: String,
}

// ── Meal data ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MealEntry {
    pub time: String,
    pub label: String,
    pub accent: String,  // hex color e.g. "#E8A87C"
    pub content: String, // multi-line text, options separated by \n
}

pub const ACCENT_COLORS: &[&str] = &[
    "#E8A87C", "#85CDCA", "#D96459", "#C7B198", "#F2D388", "#B794D6",
];

pub fn accent_idx(hex: &str) -> i32 {
    ACCENT_COLORS
        .iter()
        .position(|&c| c.eq_ignore_ascii_case(hex))
        .unwrap_or(0) as i32
}

// ── Wishlist ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WishDetails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_cents: Option<u64>,
    #[serde(default = "default_wish_qty")]
    pub qty: u32,
    #[serde(default)]
    pub shop: String,
    #[serde(default)]
    pub style: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub urgency: Option<u32>,
}

fn default_wish_qty() -> u32 {
    1
}

impl Default for WishDetails {
    fn default() -> Self {
        Self {
            price_cents: None,
            qty: default_wish_qty(),
            shop: String::new(),
            style: String::new(),
            urgency: None,
        }
    }
}

// ── Off-stock shopping ───────────────────────────────────────────────────────

/// Something to buy that is not tracked in the stock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OffStock {
    pub name: String,
    #[serde(default)]
    pub done: bool,
}

// ── App state ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppState {
    pub stock: Vec<StockItem>,
    pub checked: HashMap<String, bool>, // "cat:name" -> bool
    #[serde(default)]
    pub meals: Vec<MealEntry>,
    #[serde(default)]
    pub expiry: Vec<ExpiryItem>,
    #[serde(default)]
    pub categories: Vec<Category>,
    #[serde(default)]
    pub default_tolerance: Tolerance,
    #[serde(default)]
    pub wishlist: Vec<String>,
    /// Kept apart from `wishlist` so that older versions can still read the file.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub wish_details: BTreeMap<String, WishDetails>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offstock: Vec<OffStock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_modified: Option<String>,
}

impl AppState {
    pub fn with_defaults() -> Self {
        Self {
            categories: crate::domain::categories::default_categories(),
            ..Self::default()
        }
    }

    pub fn checked_key(cat: &str, name: &str) -> String {
        format!("{}:{}", cat, name)
    }

    /// Adds an off-stock item, or unticks it when it was already bought.
    pub fn offstock_add(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let lower = name.to_lowercase();
        match self
            .offstock
            .iter_mut()
            .find(|e| e.name.to_lowercase() == lower)
        {
            Some(extra) if extra.done => extra.done = false,
            Some(_) => return false,
            None => self.offstock.push(OffStock {
                name: name.to_string(),
                done: false,
            }),
        }
        true
    }

    pub fn offstock_toggle(&mut self, name: &str, done: bool) -> bool {
        let Some(extra) = self.offstock.iter_mut().find(|e| e.name == name) else {
            return false;
        };
        extra.done = done;
        true
    }

    /// Replaces the meal at `index`, or adds one when there is no index.
    pub fn meal_put(&mut self, index: Option<usize>, meal: MealEntry) {
        match index {
            Some(i) => {
                if let Some(slot) = self.meals.get_mut(i) {
                    *slot = meal;
                }
            }
            None => self.meals.push(meal),
        }
    }

    pub fn meal_remove(&mut self, index: usize) -> Option<MealEntry> {
        (index < self.meals.len()).then(|| self.meals.remove(index))
    }

    pub fn shopping_clear(&mut self) {
        self.checked.clear();
    }

    pub fn offstock_clear_done(&mut self) {
        self.offstock.retain(|e| !e.done);
    }
}

// ── Category metadata ────────────────────────────────────────────────────────

pub fn cat_icon(cat: &str) -> &'static str {
    match cat {
        "Boissons" => "🥤",
        "Condiments" => "🧂",
        "Nourriture" => "🍽️",
        "Snack" => "🍪",
        "Menage" => "🧹",
        "SDB" => "🧴",
        "Stock" => "📦",
        _ => "📁",
    }
}

/// Returns a hex color string for the category label in Courses view
pub fn cat_color_hex(cat: &str) -> &'static str {
    match cat {
        "Boissons" => "#85CDCA",
        "Condiments" => "#E8A87C",
        "Nourriture" => "#D96459",
        "Snack" => "#F2D388",
        "Menage" => "#C7B198",
        "SDB" => "#B794D6",
        _ => "#808080",
    }
}

pub const CAT_ORDER: &[&str] = &[
    "Boissons",
    "Condiments",
    "Nourriture",
    "Snack",
    "Menage",
    "SDB",
    "Stock",
];
