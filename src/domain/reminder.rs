use crate::domain::data::AppState;
use crate::domain::expiry::{days_until, from_iso, rel_text, to_iso};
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
pub struct Course {
    pub name: String,
    pub need: i32,
    pub color: String,
}

#[derive(Serialize, Deserialize)]
pub struct Snapshot {
    pub enabled: bool,
    pub days: i32,
    pub hour: i32,
    #[serde(default)]
    pub lang: String,
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub courses: Vec<Course>,
}

pub struct Message {
    pub title: String,
    pub body: String,
}

impl Snapshot {
    pub fn new(state: &AppState, enabled: bool, days: i32, hour: i32, lang: &str) -> Self {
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
                Some(Entry {
                    name: e.name.clone(),
                    date: to_iso(date),
                })
            })
            .collect();
        let mut courses: Vec<Course> = state
            .categories
            .iter()
            .flat_map(|cat| {
                state
                    .stock
                    .iter()
                    .filter(move |i| i.cat == cat.name && i.obj > 0 && i.qty < i.obj)
                    .map(move |i| Course {
                        name: i.name.clone(),
                        need: i.obj - i.qty,
                        color: cat.color.clone(),
                    })
            })
            .collect();
        courses.extend(state.offstock.iter().filter(|e| !e.done).map(|e| Course {
            name: e.name.clone(),
            need: 0,
            color: String::new(),
        }));
        Self {
            enabled,
            days,
            hour,
            lang: lang.to_string(),
            entries,
            courses,
        }
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string(self).map_err(std::io::Error::other)?;
        replace(&dir.join(SNAPSHOT_FILE), &text)
    }

    pub fn load(dir: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(dir.join(SNAPSHOT_FILE)).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn test_message(&self, today: Date) -> Message {
        self.message(today).unwrap_or_else(|| Message {
            title: "Oxyshop".to_string(),
            body: t!("nothing_to_report", locale = &self.lang).into_owned(),
        })
    }

    pub fn due(&self, today: Date) -> Vec<(i64, &str)> {
        let mut due: Vec<(i64, &str)> = self
            .entries
            .iter()
            .filter_map(|e| Some((days_until(from_iso(&e.date)?, today), e.name.as_str())))
            .filter(|(d, _)| *d <= i64::from(self.days))
            .collect();
        due.sort();
        due
    }

    pub fn message(&self, today: Date) -> Option<Message> {
        let due = self.due(today);
        if due.is_empty() {
            return None;
        }
        let title = match due.len() {
            1 => t!("check_one", locale = &self.lang),
            n => t!("check_many", locale = &self.lang, count = n),
        }
        .into_owned();
        let mut lines: Vec<String> = due
            .iter()
            .take(MAX_LINES)
            .map(|(d, name)| format!("{name} : {}", rel_text(*d, &self.lang)))
            .collect();
        if due.len() > MAX_LINES {
            lines.push(format!("+{}", due.len() - MAX_LINES));
        }
        Some(Message {
            title,
            body: lines.join("\n"),
        })
    }
}

/// The reminder may run while the app writes, so a file is never left half written.
fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
}

pub fn is_done(dir: &Path, today: Date) -> bool {
    std::fs::read_to_string(dir.join(DONE_FILE)).is_ok_and(|s| from_iso(&s) == Some(today))
}

pub fn mark_done(dir: &Path, today: Date) {
    let _ = replace(&dir.join(DONE_FILE), &to_iso(today));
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
    let now_secs =
        i64::from(now.hour()) * 3600 + i64::from(now.minute()) * 60 + i64::from(now.second());
    delay_secs(now_secs, hour, is_done(dir, now.date()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::data::{ExpiryItem, ExpiryLot, StockItem, Tolerance};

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
                lots: vec![ExpiryLot {
                    qty: 2,
                    date: Some("2027-01-10".into()),
                }],
            }],
            ..AppState::default()
        };
        let snapshot = Snapshot::new(&state, true, 7, 9, "fr");
        assert_eq!(snapshot.entries[0].date, "2027-02-07");
        assert!(snapshot.message(from_iso("2027-01-30").unwrap()).is_none());
        assert!(snapshot.message(from_iso("2027-01-31").unwrap()).is_some());
    }

    #[test]
    fn a_snapshot_is_saved_loaded_and_turned_into_a_message()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("oxyshop_reminder_{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let today = from_iso("2027-01-01").ok_or("date")?;
        let mut snapshot = Snapshot::new(&AppState::default(), true, 7, 9, "en");
        assert!(snapshot.message(today).is_none());
        assert_eq!(snapshot.test_message(today).title, "Oxyshop");

        for n in 0..10 {
            snapshot.entries.push(Entry {
                name: format!("item {n}"),
                date: "2027-01-02".into(),
            });
        }
        snapshot.save(&dir)?;
        let loaded = Snapshot::load(&dir).ok_or("nothing loaded")?;
        let message = loaded.test_message(today);
        assert!(message.body.ends_with("+2"));
        assert_eq!(message.body.lines().count(), MAX_LINES + 1);
        snapshot.entries.truncate(1);
        assert_eq!(
            snapshot
                .message(today)
                .ok_or("no message")?
                .body
                .lines()
                .count(),
            1
        );

        clear_done(&dir);
        assert!(!is_done(&dir, today));
        mark_done(&dir, today);
        assert!(is_done(&dir, today));
        assert!(next_delay(&dir, 9) > 0);
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn the_reminder_waits_for_its_hour() {
        assert_eq!(delay_secs(0, 9, false), 9 * 3600);
        assert_eq!(delay_secs(10 * 3600, 9, false), CATCH_UP_SECS);
        assert_eq!(delay_secs(10 * 3600, 9, true), 23 * 3600);
    }
}
