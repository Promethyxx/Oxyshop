use crate::data::AppState;
use crate::expiry::{days_until, from_iso, rel_text, to_iso};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use std::path::Path;

const SNAPSHOT_FILE: &str = "notify.json";
const DONE_FILE: &str = "notify_last";
const MAX_LINES: usize = 8;
const DAY_SECS: i64 = 86_400;
const CATCH_UP_SECS: i64 = 60;

#[derive(Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub date: String,
}

#[derive(Serialize, Deserialize)]
pub struct Snapshot {
    pub enabled: bool,
    pub days: i32,
    pub hour: i32,
    pub en: bool,
    pub entries: Vec<Entry>,
}

pub struct Message {
    pub title: String,
    pub body: String,
}

impl Snapshot {
    pub fn new(state: &AppState, enabled: bool, days: i32, hour: i32, en: bool) -> Self {
        let entries = state
            .expiry
            .iter()
            .filter_map(|e| {
                let tolerance = state.tolerance_for(&e.cat, &e.name);
                let date = e
                    .lots
                    .iter()
                    .filter_map(|l| l.date.as_deref().and_then(from_iso))
                    .map(|d| tolerance.last_day(d))
                    .min()?;
                Some(Entry { name: e.name.clone(), date: to_iso(date) })
            })
            .collect();
        Self { enabled, days, hour, en, entries }
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string(self).map_err(std::io::Error::other)?;
        std::fs::write(dir.join(SNAPSHOT_FILE), text)
    }

    pub fn load(dir: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(dir.join(SNAPSHOT_FILE)).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn test_message(&self, today: Date) -> Message {
        self.message(today).unwrap_or_else(|| Message {
            title: "Oxyshop".to_string(),
            body: if self.en { "Nothing to report" } else { "Rien à signaler" }.to_string(),
        })
    }

    pub fn message(&self, today: Date) -> Option<Message> {
        let mut due: Vec<(i64, &str)> = self
            .entries
            .iter()
            .filter_map(|e| Some((days_until(from_iso(&e.date)?, today), e.name.as_str())))
            .filter(|(d, _)| *d <= i64::from(self.days))
            .collect();
        if due.is_empty() {
            return None;
        }
        due.sort();
        let title = match (due.len(), self.en) {
            (1, false) => "1 produit à vérifier".to_string(),
            (1, true) => "1 product to check".to_string(),
            (n, false) => format!("{n} produits à vérifier"),
            (n, true) => format!("{n} products to check"),
        };
        let mut lines: Vec<String> = due
            .iter()
            .take(MAX_LINES)
            .map(|(d, name)| format!("{name} : {}", rel_text(*d, self.en)))
            .collect();
        if due.len() > MAX_LINES {
            lines.push(format!("+{}", due.len() - MAX_LINES));
        }
        Some(Message { title, body: lines.join("\n") })
    }
}

pub fn is_done(dir: &Path, today: Date) -> bool {
    std::fs::read_to_string(dir.join(DONE_FILE)).is_ok_and(|s| from_iso(&s) == Some(today))
}

pub fn mark_done(dir: &Path, today: Date) {
    let _ = std::fs::write(dir.join(DONE_FILE), to_iso(today));
}

pub fn clear_done(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(DONE_FILE));
}

pub fn delay_secs(now_secs: i64, hour: i32, done_today: bool) -> i64 {
    let target = i64::from(hour) * 3600;
    if done_today {
        DAY_SECS - now_secs + target
    } else if now_secs < target {
        target - now_secs
    } else {
        CATCH_UP_SECS
    }
}

pub fn next_delay(dir: &Path, hour: i32) -> i64 {
    let now = jiff::ZonedDateTime::now();
    let now_secs = i64::from(now.hour()) * 3600 + i64::from(now.minute()) * 60 + i64::from(now.second());
    delay_secs(now_secs, hour, is_done(dir, now.date()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{ExpiryItem, ExpiryLot, StockItem, Tolerance};

    #[test]
    fn entries_use_the_date_plus_tolerance() {
        let state = AppState {
            stock: vec![StockItem {
                name: "eggs".into(),
                cat: "c".into(),
                qty: 2,
                obj: 1,
                tolerance: Tolerance::parse("28", 0),
            }],
            expiry: vec![ExpiryItem {
                name: "eggs".into(),
                cat: "c".into(),
                lots: vec![ExpiryLot { qty: 2, date: Some("2027-01-10".into()) }],
            }],
            ..AppState::default()
        };
        let snapshot = Snapshot::new(&state, true, 7, 9, false);
        assert_eq!(snapshot.entries[0].date, "2027-02-07");
        assert!(snapshot.message(from_iso("2027-01-30").unwrap()).is_none());
        assert!(snapshot.message(from_iso("2027-01-31").unwrap()).is_some());
    }
}
