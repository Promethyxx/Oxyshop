use crate::data::{AppState, StockItem};

impl AppState {
    pub fn wish_add(&mut self, name: &str) -> bool {
        let name = name.trim();
        let wanted = name.to_lowercase();
        if name.is_empty() || self.wishlist.iter().any(|w| w.to_lowercase() == wanted) {
            return false;
        }
        self.wishlist.push(name.to_string());
        true
    }

    pub fn wish_remove(&mut self, name: &str) -> bool {
        let before = self.wishlist.len();
        self.wishlist.retain(|w| w != name);
        self.wishlist.len() != before
    }

    /// A bought wish becomes one more unit of stock in the chosen category.
    pub fn wish_to_stock(&mut self, name: &str, cat: &str) -> bool {
        if !self.categories.iter().any(|c| c.name == cat) || !self.wish_remove(name) {
            return false;
        }
        let wanted = name.to_lowercase();
        match self
            .stock
            .iter_mut()
            .find(|s| s.cat == cat && s.name.to_lowercase() == wanted)
        {
            Some(item) => item.qty += 1,
            None => self.stock.push(StockItem {
                name: name.to_string(),
                cat: cat.to_string(),
                qty: 1,
                obj: 0,
                tolerance: None,
            }),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> AppState {
        let mut s = AppState::default();
        s.category_add("A", "📁", "#808080");
        s.wish_add("Wok");
        s
    }

    #[test]
    fn add_rejects_empty_and_duplicates() {
        let mut s = state();
        assert!(!s.wish_add(" "));
        assert!(!s.wish_add("wok"));
        assert!(s.wish_add(" Knife "));
        assert_eq!(s.wishlist, vec!["Wok", "Knife"]);
    }

    #[test]
    fn bought_wish_goes_to_stock_once() {
        let mut s = state();
        assert!(!s.wish_to_stock("Wok", "missing"));
        assert!(s.wish_to_stock("Wok", "A"));
        assert!(s.wishlist.is_empty());
        assert_eq!((s.stock[0].qty, s.stock[0].obj), (1, 0));
        assert!(!s.wish_to_stock("Wok", "A"));
        s.wish_add("wok");
        assert!(s.wish_to_stock("wok", "A"));
        assert_eq!((s.stock.len(), s.stock[0].qty), (1, 2));
    }
}
