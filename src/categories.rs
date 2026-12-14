use crate::data::{AppState, CAT_ORDER, Category, StockItem, cat_color_hex, cat_icon};
use rust_i18n::t;

pub const FALLBACK_CATEGORY: &str = "Divers";

/// Built-in categories keep a fixed stored name and are translated on screen.
pub fn display_name(name: &str) -> String {
    match name {
        "Boissons" => t!("cat_drinks"),
        "Condiments" => t!("cat_condiments"),
        "Nourriture" => t!("cat_food"),
        "Snack" => t!("cat_snacks"),
        "Menage" => t!("cat_cleaning"),
        "SDB" => t!("cat_bathroom"),
        "Stock" => t!("cat_stock"),
        FALLBACK_CATEGORY => t!("cat_other"),
        _ => name.into(),
    }
    .to_string()
}

pub const CATEGORY_ICONS: &[&str] = &[
    "📁", "📦", "🥤", "🧂", "🍽️", "🍪", "🧹", "🧴", "🥦", "🍎", "🥩", "🐟", "🧀", "🍞", "🧊", "🍷",
    "🐶", "👶", "💊", "🔧", "🌱", "📎", "👕", "🎁",
];

pub const CATEGORY_COLORS: &[&str] = &[
    "#E8A87C", "#85CDCA", "#D96459", "#C7B198", "#F2D388", "#B794D6", "#7BC47F", "#808080",
];

pub fn default_categories() -> Vec<Category> {
    CAT_ORDER
        .iter()
        .map(|name| default_category(name))
        .collect()
}

fn default_category(name: &str) -> Category {
    Category {
        name: name.to_string(),
        icon: cat_icon(name).to_string(),
        color: cat_color_hex(name).to_string(),
    }
}

impl AppState {
    /// Bring data written by an older version, or imported, up to date.
    pub fn migrate(&mut self) {
        self.expiry_migrate();
        self.categories_migrate();
    }

    pub fn categories_migrate(&mut self) {
        let unnamed: Vec<(String, String)> = self
            .stock
            .iter()
            .filter(|s| s.cat.trim().is_empty())
            .map(|s| (s.cat.clone(), s.name.clone()))
            .collect();
        for (cat, name) in unnamed {
            self.move_item(&cat, &name, FALLBACK_CATEGORY);
        }

        if self.categories.is_empty() {
            self.categories = CAT_ORDER
                .iter()
                .filter(|c| self.stock.iter().any(|s| s.cat == **c))
                .map(|c| default_category(c))
                .collect();
        }
        let missing: Vec<String> = self.stock.iter().map(|s| s.cat.clone()).collect();
        for name in missing {
            if !self.categories.iter().any(|c| c.name == name) {
                self.categories.push(default_category(&name));
            }
        }
    }

    pub fn category_count(&self, name: &str) -> usize {
        self.stock.iter().filter(|s| s.cat == name).count()
    }

    fn category_name_taken(&self, name: &str, except: Option<&str>) -> bool {
        let wanted = name.to_lowercase();
        self.categories
            .iter()
            .filter(|c| Some(c.name.as_str()) != except)
            .any(|c| {
                c.name.to_lowercase() == wanted || display_name(&c.name).to_lowercase() == wanted
            })
    }

    pub fn category_add(&mut self, name: &str, icon: &str, color: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.category_name_taken(name, None) {
            return false;
        }
        self.categories.push(Category {
            name: name.to_string(),
            icon: icon.to_string(),
            color: color.to_string(),
        });
        true
    }

    pub fn category_update(&mut self, old: &str, name: &str, icon: &str, color: &str) -> bool {
        let mut name = name.trim();
        if name == display_name(old) {
            name = old;
        }
        if name.is_empty() || self.category_name_taken(name, Some(old)) {
            return false;
        }
        let Some(idx) = self.categories.iter().position(|c| c.name == old) else {
            return false;
        };
        self.categories[idx] = Category {
            name: name.to_string(),
            icon: icon.to_string(),
            color: color.to_string(),
        };
        if old != name {
            let items: Vec<String> = self.items_of(old);
            for item in items {
                self.move_item(old, &item, name);
            }
        }
        true
    }

    /// Delete a category. Its products go to `move_to`, or are deleted with it.
    pub fn category_delete(&mut self, name: &str, move_to: Option<&str>) -> bool {
        if !self.categories.iter().any(|c| c.name == name) {
            return false;
        }
        match move_to {
            Some(dest) => {
                if dest == name || !self.categories.iter().any(|c| c.name == dest) {
                    return false;
                }
                for item in self.items_of(name) {
                    self.move_item(name, &item, dest);
                }
            }
            None => {
                for item in self.items_of(name) {
                    self.checked.remove(&AppState::checked_key(name, &item));
                    self.expiry_remove(name, &item);
                }
                self.stock.retain(|s| s.cat != name);
            }
        }
        self.categories.retain(|c| c.name != name);
        true
    }

    fn items_of(&self, cat: &str) -> Vec<String> {
        self.stock
            .iter()
            .filter(|s| s.cat == cat)
            .map(|s| s.name.clone())
            .collect()
    }

    /// A product already present in the destination is merged with the moved one.
    fn move_item(&mut self, from: &str, name: &str, to: &str) {
        let Some(src) = self
            .stock
            .iter()
            .position(|s| s.cat == from && s.name == name)
        else {
            return;
        };
        match self
            .stock
            .iter()
            .position(|s| s.cat == to && s.name == name)
        {
            Some(dst) => {
                let StockItem {
                    qty,
                    obj,
                    tolerance,
                    ..
                } = self.stock[src];
                self.stock[dst].qty += qty;
                self.stock[dst].obj = self.stock[dst].obj.max(obj);
                self.stock[dst].tolerance = self.stock[dst].tolerance.or(tolerance);
                self.stock.remove(src);
            }
            None => self.stock[src].cat = to.to_string(),
        }
        if let Some(v) = self.checked.remove(&AppState::checked_key(from, name)) {
            self.checked.insert(AppState::checked_key(to, name), v);
        }
        self.expiry_rename(from, name, to, name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{ExpiryItem, ExpiryLot};

    fn item(name: &str, cat: &str, qty: i32, obj: i32) -> StockItem {
        StockItem {
            name: name.into(),
            cat: cat.into(),
            qty,
            obj,
            tolerance: None,
        }
    }

    fn state() -> AppState {
        let mut s = AppState {
            stock: vec![
                item("milk", "A", 2, 3),
                item("rice", "A", 1, 1),
                item("milk", "B", 1, 5),
            ],
            expiry: vec![ExpiryItem {
                name: "milk".into(),
                cat: "A".into(),
                lots: vec![ExpiryLot {
                    qty: 1,
                    date: Some("2027-01-01".into()),
                }],
            }],
            ..AppState::default()
        };
        s.checked.insert("A:milk".into(), true);
        s.categories_migrate();
        s
    }

    fn names(s: &AppState) -> Vec<&str> {
        s.categories.iter().map(|c| c.name.as_str()).collect()
    }

    #[test]
    fn migrate_builds_categories_from_stock() {
        let mut s = state();
        s.categories_migrate();
        assert_eq!(names(&s), vec!["A", "B"]);
    }

    #[test]
    fn migrate_keeps_default_order_and_names_unnamed() {
        let mut s = AppState {
            stock: vec![
                item("x", "SDB", 1, 1),
                item("y", "Boissons", 1, 1),
                item("z", "", 1, 1),
            ],
            ..AppState::default()
        };
        s.categories_migrate();
        assert_eq!(names(&s), vec!["Boissons", "SDB", FALLBACK_CATEGORY]);
        assert_eq!(s.stock[2].cat, FALLBACK_CATEGORY);
    }

    #[test]
    fn new_app_has_only_the_built_in_categories() {
        let mut s = AppState::with_defaults();
        s.migrate();
        assert!(s.stock.is_empty() && s.meals.is_empty());
        assert_eq!(names(&s), CAT_ORDER);
    }

    #[test]
    fn every_category_can_be_deleted_for_good() {
        let mut s = AppState::with_defaults();
        for name in CAT_ORDER {
            assert!(s.category_delete(name, None));
        }
        s.migrate();
        assert!(s.categories.is_empty());
    }

    #[test]
    fn user_names_are_shown_as_typed() {
        assert_eq!(display_name("Bricolage"), "Bricolage");
    }

    #[test]
    fn add_rejects_empty_and_duplicate_names() {
        let mut s = state();
        assert!(!s.category_add("  ", "📁", "#808080"));
        assert!(!s.category_add("a", "📁", "#808080"));
        assert!(s.category_add(" C ", "📁", "#808080"));
        assert_eq!(names(&s), vec!["A", "B", "C"]);
    }

    #[test]
    fn rename_follows_stock_expiry_and_checked() {
        let mut s = state();
        assert!(!s.category_update("A", "b", "📁", "#808080"));
        assert!(s.category_update("A", "Z", "📁", "#808080"));
        assert_eq!(s.category_count("Z"), 2);
        assert_eq!(s.expiry[0].cat, "Z");
        assert!(s.checked.contains_key("Z:milk"));
    }

    #[test]
    fn delete_moving_merges_same_name() {
        let mut s = state();
        assert!(s.category_delete("A", Some("B")));
        assert_eq!(names(&s), vec!["B"]);
        assert_eq!(s.stock.len(), 2);
        let milk = s.stock.iter().find(|i| i.name == "milk").unwrap();
        assert_eq!((milk.qty, milk.obj), (3, 5));
        assert_eq!(s.expiry[0].cat, "B");
    }

    #[test]
    fn delete_with_items_removes_them() {
        let mut s = state();
        assert!(s.category_delete("A", None));
        assert_eq!(s.stock.len(), 1);
        assert!(s.expiry.is_empty());
        assert!(s.checked.is_empty());
        assert!(s.category_delete("B", None));
    }
}
