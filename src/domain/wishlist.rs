use crate::domain::data::{AppState, StockItem, WishDetails};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WishColumn {
    Name,
    Price,
    Qty,
    Total,
    Shop,
    Style,
    Urgency,
}

impl WishColumn {
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Price,
            2 => Self::Qty,
            3 => Self::Total,
            4 => Self::Shop,
            5 => Self::Style,
            6 => Self::Urgency,
            _ => Self::Name,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WishGrouping {
    None,
    Style,
    Urgency,
}

impl WishGrouping {
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Style,
            2 => Self::Urgency,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum WishSection {
    All,
    Style(Option<String>),
    Urgency(Option<u32>),
}

#[derive(Debug, Clone)]
pub struct Wish<'a> {
    pub name: &'a str,
    pub details: WishDetails,
}

impl Wish<'_> {
    pub fn total_cents(&self) -> Option<u64> {
        self.details
            .price_cents
            .map(|p| p.saturating_mul(u64::from(self.details.qty)))
    }
}

#[derive(Debug, PartialEq)]
pub enum WishError {
    EmptyName,
    Duplicate,
    Missing,
}

/// Lowercase without Latin accents, so that "Étagère" sorts next to "Etabli".
fn sort_key(text: &str) -> String {
    let mut key = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => key.push('a'),
            'ç' => key.push('c'),
            'è' | 'é' | 'ê' | 'ë' => key.push('e'),
            'ì' | 'í' | 'î' | 'ï' => key.push('i'),
            'ñ' => key.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => key.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => key.push('u'),
            'ý' | 'ÿ' => key.push('y'),
            'œ' => key.push_str("oe"),
            'æ' => key.push_str("ae"),
            _ => key.push(c),
        }
    }
    key
}

/// Empty cells stay at the bottom in both directions, as in a spreadsheet.
fn compare_cells<T: Ord>(a: Option<T>, b: Option<T>, desc: bool) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (Some(a), Some(b)) if desc => b.cmp(&a),
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn text_cell(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| sort_key(text))
}

fn compare_wishes(a: &Wish, b: &Wish, column: WishColumn, desc: bool) -> std::cmp::Ordering {
    let (da, db) = (&a.details, &b.details);
    let by_column = match column {
        WishColumn::Name => compare_cells(text_cell(a.name), text_cell(b.name), desc),
        WishColumn::Price => compare_cells(da.price_cents, db.price_cents, desc),
        WishColumn::Qty => compare_cells(Some(da.qty), Some(db.qty), desc),
        WishColumn::Total => compare_cells(a.total_cents(), b.total_cents(), desc),
        WishColumn::Shop => compare_cells(text_cell(&da.shop), text_cell(&db.shop), desc),
        WishColumn::Style => compare_cells(text_cell(&da.style), text_cell(&db.style), desc),
        WishColumn::Urgency => compare_cells(da.urgency, db.urgency, desc),
    };
    by_column.then_with(|| sort_key(a.name).cmp(&sort_key(b.name)))
}

fn parse_price(text: &str) -> Option<u64> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let text = text.replace(',', ".");
    let (units, cents) = text.split_once('.').unwrap_or((&text, ""));
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if (units.is_empty() && cents.is_empty()) || !digits(units) || !digits(cents) || cents.len() > 2
    {
        return None;
    }
    let units: u64 = if units.is_empty() {
        0
    } else {
        units.parse().ok()?
    };
    let cents: u64 = format!("{cents:0<2}").parse().ok()?;
    units.checked_mul(100)?.checked_add(cents)
}

pub fn format_price(cents: u64) -> String {
    match cents % 100 {
        0 => (cents / 100).to_string(),
        rest => format!("{}.{rest:02}", cents / 100),
    }
}

/// Reads the edit form. `None` when a number cannot be understood.
pub fn parse_details(
    price: &str,
    qty: &str,
    shop: &str,
    style: &str,
    urgency: &str,
) -> Option<WishDetails> {
    let price_cents = match price.trim() {
        "" => None,
        p => Some(parse_price(p)?),
    };
    let qty = match qty.trim() {
        "" => 1,
        q => q.parse().ok().filter(|q| *q > 0)?,
    };
    let urgency = match urgency.trim() {
        "" => None,
        u => Some(u.parse().ok().filter(|u| *u > 0)?),
    };
    Some(WishDetails {
        price_cents,
        qty,
        shop: shop.trim().to_string(),
        style: style.trim().to_string(),
        urgency,
    })
}

impl AppState {
    fn wish_taken(&self, name: &str, except: Option<&str>) -> bool {
        let wanted = name.to_lowercase();
        self.wishlist
            .iter()
            .any(|w| Some(w.as_str()) != except && w.to_lowercase() == wanted)
    }

    pub fn wish_add(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.wish_taken(name, None) {
            return false;
        }
        self.wishlist.push(name.to_string());
        self.wish_details.remove(name);
        true
    }

    pub fn wish_details(&self, name: &str) -> WishDetails {
        self.wish_details.get(name).cloned().unwrap_or_default()
    }

    pub fn wish_update(
        &mut self,
        old: &str,
        name: &str,
        details: WishDetails,
    ) -> Result<(), WishError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(WishError::EmptyName);
        }
        if self.wish_taken(name, Some(old)) {
            return Err(WishError::Duplicate);
        }
        let Some(slot) = self.wishlist.iter_mut().find(|w| *w == old) else {
            return Err(WishError::Missing);
        };
        *slot = name.to_string();
        self.wish_details.remove(old);
        if details != WishDetails::default() {
            self.wish_details.insert(name.to_string(), details);
        }
        Ok(())
    }

    pub fn wish_remove(&mut self, name: &str) -> bool {
        let before = self.wishlist.len();
        self.wishlist.retain(|w| w != name);
        self.wish_details.remove(name);
        self.wishlist.len() != before
    }

    /// The rows of the table. Grouped views are always alphabetical inside each
    /// section, `column` and `desc` only apply to the ungrouped one.
    pub fn wish_sections(
        &self,
        grouping: WishGrouping,
        column: WishColumn,
        desc: bool,
    ) -> Vec<(WishSection, Vec<Wish<'_>>)> {
        let (column, desc) = match grouping {
            WishGrouping::None => (column, desc),
            _ => (WishColumn::Name, false),
        };
        let mut wishes: Vec<Wish> = self
            .wishlist
            .iter()
            .map(|name| Wish {
                name,
                details: self.wish_details(name),
            })
            .collect();
        wishes.sort_by(|a, b| compare_wishes(a, b, column, desc));

        let mut sections: Vec<(WishSection, Vec<Wish>)> = Vec::new();
        for wish in wishes {
            let section = match grouping {
                WishGrouping::None => WishSection::All,
                WishGrouping::Style => {
                    WishSection::Style(Some(wish.details.style.clone()).filter(|s| !s.is_empty()))
                }
                WishGrouping::Urgency => WishSection::Urgency(wish.details.urgency),
            };
            let found = sections.iter_mut().find(|(s, _)| match (s, &section) {
                (WishSection::Style(Some(a)), WishSection::Style(Some(b))) => {
                    sort_key(a) == sort_key(b)
                }
                (a, b) => a == b,
            });
            match found {
                Some((_, rows)) => rows.push(wish),
                None => sections.push((section, vec![wish])),
            }
        }
        sections.sort_by(|(a, _), (b, _)| match (a, b) {
            (WishSection::Style(a), WishSection::Style(b)) => compare_cells(
                a.as_deref().map(sort_key),
                b.as_deref().map(sort_key),
                false,
            ),
            (WishSection::Urgency(a), WishSection::Urgency(b)) => compare_cells(*a, *b, false),
            _ => std::cmp::Ordering::Equal,
        });
        sections
    }

    /// A bought wish adds its quantity to the stock of the chosen category.
    pub fn wish_to_stock(&mut self, name: &str, cat: &str) -> bool {
        let qty = i32::try_from(self.wish_details(name).qty).unwrap_or(i32::MAX);
        if !self.categories.iter().any(|c| c.name == cat) || !self.wish_remove(name) {
            return false;
        }
        let wanted = name.to_lowercase();
        match self
            .stock
            .iter_mut()
            .find(|s| s.cat == cat && s.name.to_lowercase() == wanted)
        {
            Some(item) => item.qty = item.qty.saturating_add(qty),
            None => self.stock.push(StockItem {
                name: name.to_string(),
                cat: cat.to_string(),
                qty,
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

    fn add(s: &mut AppState, name: &str, price: &str, style: &str, urgency: &str) {
        s.wish_add(name);
        let details = parse_details(price, "", "", style, urgency).unwrap();
        s.wish_update(name, name, details).unwrap();
    }

    fn names(s: &AppState, grouping: WishGrouping, column: WishColumn, desc: bool) -> Vec<&str> {
        s.wish_sections(grouping, column, desc)
            .iter()
            .flat_map(|(_, rows)| rows.iter().map(|w| w.name))
            .collect()
    }

    fn table() -> AppState {
        let mut s = AppState::default();
        add(&mut s, "Chair", "249", "Furniture", "1");
        add(&mut s, "Étagère", "30", "furniture", "2");
        add(&mut s, "Amp", "", "", "1");
        add(&mut s, "Fan", "50", "Appliances", "");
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
        let details = parse_details("", "3", "", "", "").unwrap();
        s.wish_update("wok", "wok", details).unwrap();
        assert!(s.wish_to_stock("wok", "A"));
        assert_eq!((s.stock.len(), s.stock[0].qty), (1, 4));
        assert!(s.wish_details.is_empty());
    }

    #[test]
    fn update_renames_and_keeps_names_unique() {
        let mut s = state();
        s.wish_add("Knife");
        let details = parse_details("12,5", "2", " Ikea ", "Kitchen", "1").unwrap();
        assert_eq!(
            s.wish_update("Wok", "knife", details.clone()),
            Err(WishError::Duplicate)
        );
        assert_eq!(
            s.wish_update("Wok", " ", details.clone()),
            Err(WishError::EmptyName)
        );
        assert_eq!(s.wish_update("Wok", "wok", details.clone()), Ok(()));
        assert_eq!(s.wishlist, vec!["wok", "Knife"]);
        assert_eq!(s.wish_details("wok"), details);
        assert_eq!(details.shop, "Ikea");
    }

    #[test]
    fn prices_and_numbers_are_checked() {
        assert_eq!(parse_price("249"), Some(24900));
        assert_eq!(parse_price("1 249,9"), Some(124990));
        assert_eq!(parse_price(".05"), Some(5));
        for bad in ["", ".", "-1", "1.234", "abc", "99999999999999999999"] {
            assert_eq!(parse_price(bad), None, "{bad}");
        }
        assert_eq!(format_price(24900), "249");
        assert_eq!(format_price(124990), "1249.90");
        assert!(parse_details("", "0", "", "", "").is_none());
        assert!(parse_details("", "", "", "", "high").is_none());
    }

    #[test]
    fn columns_sort_with_empty_cells_last() {
        let s = table();
        let by = |column, desc| names(&s, WishGrouping::None, column, desc);
        assert_eq!(
            by(WishColumn::Name, false),
            ["Amp", "Chair", "Étagère", "Fan"]
        );
        assert_eq!(
            by(WishColumn::Price, false),
            ["Étagère", "Fan", "Chair", "Amp"]
        );
        assert_eq!(
            by(WishColumn::Price, true),
            ["Chair", "Fan", "Étagère", "Amp"]
        );
    }

    #[test]
    fn grouped_views_stay_alphabetical() {
        let s = table();
        let by = |grouping| names(&s, grouping, WishColumn::Price, true);
        assert_eq!(by(WishGrouping::Style), ["Fan", "Chair", "Étagère", "Amp"]);
        assert_eq!(
            by(WishGrouping::Urgency),
            ["Amp", "Chair", "Étagère", "Fan"]
        );
        let styles = s.wish_sections(WishGrouping::Style, WishColumn::Name, false);
        assert_eq!(styles.len(), 3);
    }

    #[test]
    fn files_without_details_still_load() {
        let s: AppState =
            serde_json::from_str(r#"{"stock":[],"checked":{},"wishlist":["Wok"]}"#).unwrap();
        assert_eq!(s.wish_details("Wok"), WishDetails::default());
        assert_eq!(s.wish_details("Wok").qty, 1);
    }
}
