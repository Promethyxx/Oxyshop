//! What can be done to the products in stock, independently of the window.

use crate::domain::data::{AppState, StockItem};

/// A product as a view or a dialog remembers it. Its position is only a hint, since the
/// list can change in the meantime.
#[derive(Debug, Clone)]
pub struct Product {
    pub cat: String,
    pub name: String,
    pub hint: usize,
}

/// The category already has a product of this name.
#[derive(Debug, PartialEq)]
pub struct Duplicate;

impl AppState {
    /// Where the product is now, preferring its former position between two of the same name.
    /// Adds a product with nothing in stock, unless the category already has it.
    pub fn stock_create(&mut self, cat: &str, name: &str) -> bool {
        if self.stock_taken(cat, name, None) {
            return false;
        }
        self.stock.push(StockItem {
            name: name.to_string(),
            cat: cat.to_string(),
            qty: 0,
            obj: 0,
            tolerance: None,
        });
        self.categories_migrate();
        true
    }

    pub fn stock_locate(&self, product: &Product) -> Option<usize> {
        let same = |s: &StockItem| s.cat == product.cat && s.name == product.name;
        if self.stock.get(product.hint).is_some_and(same) {
            Some(product.hint)
        } else {
            self.stock.iter().position(same)
        }
    }

    /// Whether another product of the category already has this name, ignoring case.
    pub fn stock_taken(&self, cat: &str, name: &str, except: Option<usize>) -> bool {
        let wanted = name.to_lowercase();
        self.stock
            .iter()
            .enumerate()
            .any(|(i, s)| Some(i) != except && s.cat == cat && s.name.to_lowercase() == wanted)
    }

    /// Whether another stock line uses the same expiry dates as this one.
    pub fn shares_dates(&self, index: usize) -> bool {
        self.stock.get(index).is_some_and(|item| {
            self.stock
                .iter()
                .enumerate()
                .any(|(i, s)| i != index && s.cat == item.cat && s.name == item.name)
        })
    }

    pub fn stock_delete(&mut self, index: usize) -> Option<StockItem> {
        if index >= self.stock.len() {
            return None;
        }
        let shared = self.shares_dates(index);
        let removed = self.stock.remove(index);
        if !shared {
            self.expiry_remove(&removed.cat, &removed.name);
        }
        Some(removed)
    }

    /// Adds a product, or replaces the one at `edited`. Its expiry dates follow it.
    pub fn stock_put(&mut self, edited: Option<usize>, item: StockItem) -> Result<(), Duplicate> {
        let old = edited.and_then(|i| self.stock.get(i).cloned().map(|old| (i, old)));
        let except = old.as_ref().map(|(i, _)| *i);
        let renamed = old.as_ref().is_none_or(|(_, old)| {
            old.cat != item.cat || old.name.to_lowercase() != item.name.to_lowercase()
        });
        if renamed && self.stock_taken(&item.cat, &item.name, except) {
            return Err(Duplicate);
        }
        match old {
            Some((i, old)) => {
                let shared = self.shares_dates(i);
                let used = old.qty - item.qty;
                if !shared {
                    self.expiry_rename(&old.cat, &old.name, &item.cat, &item.name);
                }
                self.expiry_consume(&item.cat, &item.name, used);
                self.stock[i] = item;
            }
            None => self.stock.push(item),
        }
        self.categories_migrate();
        Ok(())
    }

    pub fn stock_add_one(&mut self, index: usize) {
        if let Some(item) = self.stock.get_mut(index) {
            item.qty = item.qty.saturating_add(1);
        }
    }

    pub fn stock_use_one(&mut self, index: usize) {
        if let Some(qty) = self.stock.get(index).map(|item| item.qty)
            && qty > 0
        {
            self.stock_set_quantity(index, qty - 1);
        }
    }

    /// The units used up are taken from the lots expiring first.
    pub fn stock_set_quantity(&mut self, index: usize, qty: i32) -> bool {
        let Some(item) = self.stock.get_mut(index) else {
            return false;
        };
        let used = item.qty - qty;
        item.qty = qty;
        let (cat, name) = (item.cat.clone(), item.name.clone());
        self.expiry_consume(&cat, &name, used);
        true
    }

    pub fn stock_set_target(&mut self, index: usize, target: i32) -> bool {
        let Some(item) = self.stock.get_mut(index) else {
            return false;
        };
        item.obj = target;
        true
    }

    /// Ticks a product of the shopping list, and returns how many units that added.
    pub fn shopping_tick(&mut self, index: usize) -> Option<i32> {
        let item = self.stock.get_mut(index)?;
        let need = (item.obj - item.qty).max(0);
        item.qty += need;
        let key = AppState::checked_key(&item.cat, &item.name);
        self.checked.insert(key, true);
        Some(need)
    }

    /// Takes back the units a tick added.
    pub fn shopping_untick(&mut self, index: usize, added: i32) {
        let Some(item) = self.stock.get_mut(index) else {
            return;
        };
        item.qty = (item.qty - added).max(0);
        let (cat, name, left) = (item.cat.clone(), item.name.clone(), item.qty);
        self.checked
            .insert(AppState::checked_key(&cat, &name), false);
        self.expiry_trim(&cat, &name, left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn milk(qty: i32) -> StockItem {
        StockItem {
            name: "Milk".into(),
            cat: "Fridge".into(),
            qty,
            obj: 6,
            tolerance: None,
        }
    }

    #[test]
    fn dates_stay_while_a_twin_line_remains() {
        let mut s = AppState::default();
        for _ in 0..2 {
            s.stock.push(StockItem {
                name: "Milk".into(),
                cat: "Fridge".into(),
                qty: 1,
                obj: 0,
                tolerance: None,
            });
        }
        s.expiry_add_lot("Fridge", "Milk", 1, None);
        s.stock_delete(0);
        assert_eq!(s.expiry.len(), 1);
        s.stock_delete(0);
        assert!(s.expiry.is_empty());
    }

    #[test]
    fn a_product_is_found_again_after_the_list_moved() {
        let mut s = AppState::default();
        s.stock.push(milk(1));
        let product = Product {
            cat: "Fridge".into(),
            name: "Milk".into(),
            hint: 0,
        };
        let mut other = milk(1);
        other.name = "Eggs".into();
        s.stock.insert(0, other);
        assert_eq!(s.stock_locate(&product), Some(1));
        s.stock.remove(1);
        assert_eq!(s.stock_locate(&product), None);
    }

    #[test]
    fn a_tick_is_taken_back_exactly() {
        let mut s = AppState::default();
        assert_eq!(s.stock_put(None, milk(2)), Ok(()));
        assert_eq!(s.stock_put(None, milk(1)), Err(Duplicate));
        assert_eq!(s.shopping_tick(0), Some(4));
        assert_eq!(s.stock[0].qty, 6);
        s.shopping_untick(0, 4);
        assert_eq!(s.stock[0].qty, 2);
        s.stock_use_one(0);
        s.stock_add_one(0);
        assert!(s.stock_set_target(0, 3));
        assert!(!s.stock_set_quantity(1, 3));
        assert_eq!((s.stock[0].qty, s.stock[0].obj), (2, 3));
    }
}
