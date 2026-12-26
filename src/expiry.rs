use crate::data::{AppState, ExpiryItem, ExpiryLot, StockItem, Tolerance, ToleranceUnit};
use jiff::{Span, civil::Date};

const MAX_TOLERANCE: i32 = 999;
const UNITS: [ToleranceUnit; 3] = [
    ToleranceUnit::Day,
    ToleranceUnit::Month,
    ToleranceUnit::Year,
];

impl Tolerance {
    /// An empty or invalid number means no value.
    pub fn parse(value: &str, unit: i32) -> Option<Self> {
        let value: i32 = value.trim().parse().ok()?;
        Some(Self {
            value: value.clamp(0, MAX_TOLERANCE),
            unit: UNITS.get(usize::try_from(unit).ok()?).copied()?,
        })
    }

    pub fn unit_index(self) -> i32 {
        UNITS.iter().position(|u| *u == self.unit).unwrap_or(0) as i32
    }

    /// Last day a product dated `date` is kept.
    pub fn last_day(self, date: Date) -> Date {
        let value = self.value.clamp(0, MAX_TOLERANCE);
        let span = match self.unit {
            ToleranceUnit::Day => Span::new().days(value),
            ToleranceUnit::Month => Span::new().months(value),
            ToleranceUnit::Year => Span::new().years(value),
        };
        date.checked_add(span).unwrap_or(Date::MAX)
    }
}

pub fn today() -> Date {
    jiff::ZonedDateTime::now().date()
}

pub fn to_iso(d: Date) -> String {
    d.strftime("%Y-%m-%d").to_string()
}

pub fn to_display(d: Date) -> String {
    d.strftime("%d.%m.%Y").to_string()
}

pub fn to_short(d: Date, year_first: bool) -> String {
    let format = if year_first { "%y.%m.%d" } else { "%d.%m.%y" };
    d.strftime(format).to_string()
}

pub fn from_iso(s: &str) -> Option<Date> {
    Date::strptime("%Y-%m-%d", s).ok()
}

pub fn quick_date(kind: i32, from: Date) -> Option<Date> {
    match kind {
        0 => from.checked_add(Span::new().days(3)).ok(),
        1 => from.checked_add(Span::new().days(7)).ok(),
        _ => from.checked_add(Span::new().months(1)).ok(),
    }
}

fn make_date(y: i32, m: u32, d: u32) -> Option<Date> {
    Date::new(
        i16::try_from(y).ok()?,
        i8::try_from(m).ok()?,
        i8::try_from(d).ok()?,
    )
    .ok()
}

fn last_day_of_month(year: i32, month: u32) -> Option<Date> {
    make_date(year, month, 1).map(|d| d.last_of_month())
}

fn expand_year(y: i32) -> i32 {
    if y < 100 { 2000 + y } else { y }
}

pub fn parse_date(input: &str, today: Date) -> Option<Date> {
    let input = input.trim();
    if !input.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    let parts: Vec<&str> = input
        .split(['.', '/', '-', ' ', ','])
        .filter(|p| !p.is_empty())
        .collect();
    let nums: Vec<i32> = parts
        .iter()
        .map(|p| p.parse::<i32>().ok())
        .collect::<Option<Vec<i32>>>()?;
    match nums.as_slice() {
        [a, b, c] => {
            if parts[0].len() == 4 {
                make_date(*a, u32::try_from(*b).ok()?, u32::try_from(*c).ok()?)
            } else {
                make_date(
                    expand_year(*c),
                    u32::try_from(*b).ok()?,
                    u32::try_from(*a).ok()?,
                )
            }
        }
        [a, b] => {
            if parts[0].len() == 4 {
                last_day_of_month(*a, u32::try_from(*b).ok()?)
            } else if *b >= 100 {
                last_day_of_month(*b, u32::try_from(*a).ok()?)
            } else if *b <= 12 {
                let day = u32::try_from(*a).ok()?;
                let month = u32::try_from(*b).ok()?;
                let year = i32::from(today.year());
                match make_date(year, month, day) {
                    Some(d) if d >= today => Some(d),
                    _ => make_date(year + 1, month, day),
                }
            } else {
                last_day_of_month(expand_year(*b), u32::try_from(*a).ok()?)
            }
        }
        _ => None,
    }
}

pub fn days_until(date: Date, today: Date) -> i64 {
    date.since(today)
        .map(|s| i64::from(s.get_days()))
        .unwrap_or(0)
}

pub fn lot_status(days: Option<i64>) -> i32 {
    match days {
        None => 0,
        Some(d) if d < 0 => 1,
        Some(d) if d <= 7 => 2,
        Some(_) => 3,
    }
}

pub fn rel_text(days: i64, locale: &str) -> String {
    match days {
        d if d < 0 => t!("expired_ago", locale = locale, count = -d),
        0 => t!("today", locale = locale),
        1 => t!("tomorrow", locale = locale),
        d => t!("in_days", locale = locale, count = d),
    }
    .into_owned()
}

impl AppState {
    pub fn expiry_find(&self, cat: &str, name: &str) -> Option<usize> {
        self.expiry
            .iter()
            .position(|e| e.cat == cat && e.name == name)
    }

    pub fn expiry_find_key(&self, key: &str) -> Option<usize> {
        self.expiry
            .iter()
            .position(|e| AppState::checked_key(&e.cat, &e.name) == key)
    }

    pub fn expiry_resolve_key(&self, key: &str) -> Option<(String, String)> {
        self.stock
            .iter()
            .map(|s| (&s.cat, &s.name))
            .chain(self.expiry.iter().map(|e| (&e.cat, &e.name)))
            .find(|(c, n)| AppState::checked_key(c, n) == key)
            .map(|(c, n)| (c.clone(), n.clone()))
    }

    fn expiry_entry_mut(&mut self, cat: &str, name: &str) -> &mut ExpiryItem {
        let idx = match self.expiry_find(cat, name) {
            Some(i) => i,
            None => {
                self.expiry.push(ExpiryItem {
                    name: name.to_string(),
                    cat: cat.to_string(),
                    lots: Vec::new(),
                });
                self.expiry.len() - 1
            }
        };
        &mut self.expiry[idx]
    }

    pub fn expiry_prune(&mut self) {
        for e in &mut self.expiry {
            e.lots.retain(|l| l.qty > 0);
        }
        self.expiry.retain(|e| !e.lots.is_empty());
    }

    /// Keep dated lots only, and make sure every dated product exists in the stock.
    pub fn expiry_migrate(&mut self) {
        for e in &mut self.expiry {
            e.lots.retain(|l| l.date.is_some());
        }
        self.expiry_prune();
        for e in &self.expiry {
            if !self
                .stock
                .iter()
                .any(|s| s.cat == e.cat && s.name == e.name)
            {
                self.stock.push(StockItem {
                    name: e.name.clone(),
                    cat: e.cat.clone(),
                    qty: total_qty(&e.lots),
                    obj: 0,
                    tolerance: None,
                });
            }
        }
    }

    pub fn expiry_dated(&self, cat: &str, name: &str) -> i32 {
        self.expiry_find(cat, name)
            .map_or(0, |i| total_qty(&self.expiry[i].lots))
    }

    /// Units used up: take them from the lots expiring first.
    pub fn expiry_consume(&mut self, cat: &str, name: &str, n: i32) {
        let Some(idx) = self.expiry_find(cat, name) else {
            return;
        };
        let mut lots: Vec<&mut ExpiryLot> = self.expiry[idx].lots.iter_mut().collect();
        lots.sort_by(|a, b| a.date.cmp(&b.date));
        take(lots, n);
        self.expiry_prune();
    }

    /// A purchase was unticked: dated units cannot outnumber the stock.
    pub fn expiry_trim(&mut self, cat: &str, name: &str, stock_qty: i32) {
        let extra = self.expiry_dated(cat, name).saturating_sub(stock_qty);
        let Some(idx) = self.expiry_find(cat, name) else {
            return;
        };
        let mut lots: Vec<&mut ExpiryLot> = self.expiry[idx].lots.iter_mut().collect();
        lots.sort_by(|a, b| b.date.cmp(&a.date));
        take(lots, extra);
        self.expiry_prune();
    }

    /// Dating more units than the stock holds raises the stock.
    pub fn expiry_cover(&mut self, cat: &str, name: &str) {
        let dated = self.expiry_dated(cat, name);
        if let Some(s) = self
            .stock
            .iter_mut()
            .find(|s| s.cat == cat && s.name == name)
        {
            s.qty = s.qty.max(dated);
        }
    }

    pub fn expiry_remove(&mut self, cat: &str, name: &str) {
        self.expiry.retain(|e| e.cat != cat || e.name != name);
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

    pub fn expiry_rename(&mut self, old_cat: &str, old_name: &str, new_cat: &str, new_name: &str) {
        if old_cat == new_cat && old_name == new_name {
            return;
        }
        if let Some(i) = self.expiry_find(old_cat, old_name) {
            let mut moved = self.expiry.remove(i);
            match self.expiry_find(new_cat, new_name) {
                Some(j) => self.expiry[j].lots.append(&mut moved.lots),
                None => {
                    moved.cat = new_cat.to_string();
                    moved.name = new_name.to_string();
                    self.expiry.push(moved);
                }
            }
        }
    }

    pub fn expiry_add_lot(&mut self, cat: &str, name: &str, qty: i32, date: Option<Date>) {
        self.expiry_entry_mut(cat, name).lots.push(ExpiryLot {
            qty,
            date: date.map(to_iso),
        });
    }

    pub fn expiry_set_lot(&mut self, key: &str, lot: usize, qty: i32, date: Option<Date>) -> bool {
        let Some(idx) = self.expiry_find_key(key) else {
            return false;
        };
        let Some(l) = self.expiry[idx].lots.get_mut(lot) else {
            return false;
        };
        l.qty = qty;
        l.date = date.map(to_iso);
        true
    }

    pub fn expiry_delete_lot(&mut self, key: &str, lot: usize) -> bool {
        let Some(idx) = self.expiry_find_key(key) else {
            return false;
        };
        if lot >= self.expiry[idx].lots.len() {
            return false;
        }
        self.expiry[idx].lots.remove(lot);
        self.expiry_prune();
        true
    }

    pub fn expiry_retire(&mut self, key: &str, lot: usize, n: i32) -> Option<i32> {
        let idx = self.expiry_find_key(key)?;
        let cat = self.expiry[idx].cat.clone();
        let name = self.expiry[idx].name.clone();
        let l = self.expiry[idx].lots.get_mut(lot)?;
        let taken = n.min(l.qty).max(0);
        l.qty -= taken;
        self.expiry_prune();
        if taken > 0
            && let Some(s) = self
                .stock
                .iter_mut()
                .find(|s| s.cat == cat && s.name == name)
        {
            s.qty = s.qty.saturating_sub(taken).max(0);
        }
        Some(taken)
    }

    pub fn tolerance_for(&self, cat: &str, name: &str) -> Tolerance {
        self.stock
            .iter()
            .find(|s| s.cat == cat && s.name == name)
            .and_then(|s| s.tolerance)
            .unwrap_or(self.default_tolerance)
    }

    /// Remove every lot past its date by more than the tolerance and lower the stock.
    /// Returns the removed quantity per product.
    pub fn expiry_remove_expired(&mut self, today: Date) -> Vec<(String, i32)> {
        let mut removed = Vec::new();
        let tolerances: Vec<Tolerance> = self
            .expiry
            .iter()
            .map(|e| self.tolerance_for(&e.cat, &e.name))
            .collect();
        for (e, tolerance) in self.expiry.iter_mut().zip(tolerances) {
            let mut total = 0i32;
            e.lots.retain(|l| {
                let expired = l
                    .date
                    .as_deref()
                    .and_then(from_iso)
                    .is_some_and(|d| today > tolerance.last_day(d));
                if expired {
                    total = total.saturating_add(l.qty);
                }
                !expired
            });
            if total == 0 {
                continue;
            }
            if let Some(s) = self
                .stock
                .iter_mut()
                .find(|s| s.cat == e.cat && s.name == e.name)
            {
                s.qty = s.qty.saturating_sub(total).max(0);
            }
            removed.push((e.name.clone(), total));
        }
        self.expiry_prune();
        removed
    }
}

fn total_qty(lots: &[ExpiryLot]) -> i32 {
    lots.iter().fold(0, |sum, l| sum.saturating_add(l.qty))
}

fn take(lots: Vec<&mut ExpiryLot>, n: i32) {
    let mut left = n.max(0);
    for l in lots {
        let taken = left.min(l.qty).max(0);
        l.qty -= taken;
        left -= taken;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(qty: i32, lots: &[(i32, Option<&str>)]) -> AppState {
        let mut s = AppState::with_defaults();
        s.stock = vec![StockItem {
            name: "a".into(),
            cat: "c".into(),
            qty,
            obj: 1,
            tolerance: None,
        }];
        s.expiry = vec![ExpiryItem {
            name: "a".into(),
            cat: "c".into(),
            lots: lots
                .iter()
                .map(|(q, d)| ExpiryLot {
                    qty: *q,
                    date: d.map(String::from),
                })
                .collect(),
        }];
        s
    }

    fn lots(s: &AppState) -> Vec<(i32, String)> {
        s.expiry
            .iter()
            .flat_map(|e| &e.lots)
            .map(|l| (l.qty, l.date.clone().unwrap_or_default()))
            .collect()
    }

    #[test]
    fn consume_takes_soonest_first() {
        let mut s = state(5, &[(2, Some("2027-03-01")), (2, Some("2027-01-01"))]);
        s.expiry_consume("c", "a", 3);
        assert_eq!(lots(&s), vec![(1, "2027-03-01".to_string())]);
    }

    #[test]
    fn trim_takes_latest_only_when_over_stock() {
        let mut s = state(5, &[(2, Some("2027-03-01")), (2, Some("2027-01-01"))]);
        s.expiry_trim("c", "a", 4);
        assert_eq!(lots(&s).len(), 2);
        s.expiry_trim("c", "a", 2);
        assert_eq!(lots(&s), vec![(2, "2027-01-01".to_string())]);
    }

    #[test]
    fn remove_expired_keeps_today_and_lowers_stock() {
        let mut s = state(
            5,
            &[
                (2, Some("2026-12-31")),
                (1, Some("2027-01-01")),
                (1, Some("2027-02-01")),
            ],
        );
        let today = from_iso("2027-01-01").unwrap();
        assert_eq!(s.expiry_remove_expired(today), vec![("a".to_string(), 2)]);
        assert_eq!(s.stock[0].qty, 3);
        assert_eq!(lots(&s).len(), 2);
        assert!(s.expiry_remove_expired(today).is_empty());
    }

    #[test]
    fn remove_expired_never_goes_below_zero() {
        let mut s = state(1, &[(3, Some("2026-01-01"))]);
        s.expiry_remove_expired(from_iso("2027-01-01").unwrap());
        assert_eq!(s.stock[0].qty, 0);
        assert!(s.expiry.is_empty());
    }

    #[test]
    fn huge_quantities_do_not_overflow() {
        let date = Some("2027-01-01");
        let mut s = state(0, &[(i32::MAX, date), (i32::MAX, date)]);
        assert_eq!(s.expiry_dated("c", "a"), i32::MAX);
        s.expiry_trim("c", "a", i32::MIN);
        s.expiry_remove_expired(Date::MAX);
        assert_eq!(s.stock[0].qty, 0);
    }

    #[test]
    fn product_tolerance_overrides_default() {
        let mut s = state(2, &[(2, Some("2027-01-01"))]);
        s.default_tolerance = Tolerance {
            value: 1,
            unit: ToleranceUnit::Year,
        };
        s.stock[0].tolerance = Tolerance::parse("28", 0);
        assert!(
            s.expiry_remove_expired(from_iso("2027-01-29").unwrap())
                .is_empty()
        );
        assert_eq!(
            s.expiry_remove_expired(from_iso("2027-01-30").unwrap())
                .len(),
            1
        );
    }

    #[test]
    fn tolerance_counts_calendar_months_and_years() {
        let date = from_iso("2027-01-31").unwrap();
        let last = |v, u| to_iso(Tolerance::parse(v, u).unwrap().last_day(date));
        assert_eq!(last("1", 1), "2027-02-28");
        assert_eq!(last("1", 2), "2028-01-31");
        assert_eq!(Tolerance::parse("", 0), None);
        assert_eq!(Tolerance::parse("5000", 2).unwrap().value, 999);
    }

    #[test]
    fn migrate_drops_undated_and_adds_missing_products() {
        let mut s = state(3, &[(3, None)]);
        s.expiry.push(ExpiryItem {
            name: "salad".into(),
            cat: "c".into(),
            lots: vec![ExpiryLot {
                qty: 2,
                date: Some("2027-01-01".into()),
            }],
        });
        s.expiry_migrate();
        s.expiry_migrate();
        assert_eq!(s.expiry.len(), 1);
        assert_eq!(s.stock.len(), 2);
        assert_eq!((s.stock[1].qty, s.stock[1].obj), (2, 0));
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
}
