//! Three-way merge of two copies of the data, using the last synchronised one as reference.

use crate::domain::data::AppState;
use serde_json::{Map, Value, json};

const SEPARATOR: char = '\u{1f}';
/// Collections, entries and their fields. Anything deeper is taken as one block.
const DEPTH: usize = 3;
const LISTS: [&str; 6] = [
    "stock",
    "expiry",
    "categories",
    "offstock",
    "meals",
    "wishlist",
];

/// Something both sides changed differently. `None` is a removal.
#[derive(Debug, Clone, PartialEq)]
pub struct Conflict {
    pub path: Vec<String>,
    pub local: Option<Value>,
    pub remote: Option<Value>,
}

impl Conflict {
    /// The entry and the field concerned, as typed by the user.
    pub fn parts(&self) -> (&str, Vec<&str>, Option<&str>) {
        let collection = self.path.first().map_or("", String::as_str);
        let entry = self.path.get(1).map_or_else(Vec::new, |key| {
            key.split(SEPARATOR).filter(|p| !p.is_empty()).collect()
        });
        (collection, entry, self.path.get(2).map(String::as_str))
    }
}

/// The outcome of a merge that leaves the choices to the user.
pub struct Split {
    /// For this device: its own value wherever there is a conflict
    pub local: AppState,
    /// For the server: the value it already had
    pub remote: AppState,
    /// The new reference, unchanged on conflicts so that they are found again
    pub base: Value,
    pub conflicts: Vec<Conflict>,
}

#[derive(Default)]
struct Outcome {
    local: Option<Value>,
    remote: Option<Value>,
    base: Option<Value>,
}

impl Outcome {
    fn agreed(value: Option<&Value>) -> Self {
        Self {
            local: value.cloned(),
            remote: value.cloned(),
            base: value.cloned(),
        }
    }
}

fn walk(
    base: Option<&Value>,
    local: Option<&Value>,
    remote: Option<&Value>,
    path: &mut Vec<String>,
    conflicts: &mut Vec<Conflict>,
) -> Outcome {
    if local == remote || remote == base {
        return Outcome::agreed(local);
    }
    if local == base {
        return Outcome::agreed(remote);
    }
    if path.len() < DEPTH
        && let (Some(Value::Object(l)), Some(Value::Object(r))) = (local, remote)
    {
        let empty = Map::new();
        let b = base.and_then(Value::as_object);
        let keys: std::collections::BTreeSet<&String> = l
            .keys()
            .chain(r.keys())
            .chain(b.unwrap_or(&empty).keys())
            .collect();
        let (mut mine, mut theirs, mut agreed) = (Map::new(), Map::new(), Map::new());
        for key in keys {
            path.push(key.clone());
            let outcome = walk(
                b.and_then(|b| b.get(key)),
                l.get(key),
                r.get(key),
                path,
                conflicts,
            );
            path.pop();
            mine.extend(outcome.local.map(|v| (key.clone(), v)));
            theirs.extend(outcome.remote.map(|v| (key.clone(), v)));
            agreed.extend(outcome.base.map(|v| (key.clone(), v)));
        }
        return Outcome {
            local: Some(Value::Object(mine)),
            remote: Some(Value::Object(theirs)),
            base: Some(Value::Object(agreed)),
        };
    }
    conflicts.push(Conflict {
        path: path.clone(),
        local: local.cloned(),
        remote: remote.cloned(),
    });
    Outcome {
        local: local.cloned(),
        remote: remote.cloned(),
        base: base.cloned(),
    }
}

type Entries = Vec<(String, Value)>;

/// The entries of each list with what identifies them, in their order.
fn entries(state: &AppState) -> Result<Vec<(&'static str, Entries)>, String> {
    let value = serde_json::to_value(state).map_err(|e| e.to_string())?;
    let mut lists = Vec::new();
    for name in LISTS {
        let mut seen = std::collections::HashMap::new();
        let mut list = Vec::new();
        for item in value[name].as_array().into_iter().flatten() {
            let text = |field: &str| item[field].as_str().unwrap_or_default();
            let (mut key, item) = match name {
                "stock" | "expiry" => (
                    format!("{}{SEPARATOR}{}", text("cat"), text("name")),
                    item.clone(),
                ),
                "meals" => (
                    format!("{}{SEPARATOR}{}", text("time"), text("label")),
                    item.clone(),
                ),
                "wishlist" => {
                    let wish = item.as_str().unwrap_or_default();
                    let details = value["wish_details"][wish].clone();
                    (
                        wish.to_string(),
                        json!({ "name": wish, "details": details }),
                    )
                }
                _ => (text("name").to_string(), item.clone()),
            };
            // Entries sharing a name are told apart by their rank
            let rank = seen.entry(key.clone()).or_insert(0);
            if *rank > 0 {
                key = format!("{key}{SEPARATOR}{SEPARATOR}{rank}");
            }
            *rank += 1;
            list.push((key, item));
        }
        lists.push((name, list));
    }
    Ok(lists)
}

/// The data with its lists turned into maps, the form in which it is compared.
pub fn canonical(state: &AppState) -> Result<Value, String> {
    let mut map = Map::new();
    for (name, list) in entries(state)? {
        map.insert(name.into(), Value::Object(list.into_iter().collect()));
    }
    map.insert("checked".into(), json!(state.checked));
    map.insert("default_tolerance".into(), json!(state.default_tolerance));
    Ok(Value::Object(map))
}

/// The keys of `first`, with those only `second` has placed after their neighbour.
fn weave(first: &[(String, Value)], second: &[(String, Value)]) -> Vec<String> {
    let mut order: Vec<String> = first.iter().map(|(k, _)| k.clone()).collect();
    let mut next = 0;
    for (key, _) in second {
        match order.iter().position(|k| k == key) {
            Some(found) => next = found + 1,
            None => {
                order.insert(next.min(order.len()), key.clone());
                next += 1;
            }
        }
    }
    order
}

/// Turns the compared form back into data, in the order of `first` then `second`.
fn rebuild(merged: &Value, first: &AppState, second: &AppState) -> Result<AppState, String> {
    let (first_lists, second_lists) = (entries(first)?, entries(second)?);
    let mut out = Map::new();
    let mut details = Map::new();
    for ((name, mine), (_, theirs)) in first_lists.iter().zip(&second_lists) {
        let list: Vec<Value> = weave(mine, theirs)
            .iter()
            .filter_map(|key| merged[*name].get(key))
            .map(|item| {
                if *name != "wishlist" {
                    return item.clone();
                }
                let wish = item["name"].clone();
                if let (Some(wish), false) = (wish.as_str(), item["details"].is_null()) {
                    details.insert(wish.into(), item["details"].clone());
                }
                wish
            })
            .collect();
        out.insert((*name).into(), Value::Array(list));
    }
    out.insert("wish_details".into(), Value::Object(details));
    out.insert("checked".into(), merged["checked"].clone());
    out.insert(
        "default_tolerance".into(),
        merged["default_tolerance"].clone(),
    );
    let mut state: AppState =
        serde_json::from_value(Value::Object(out)).map_err(|e| e.to_string())?;
    state.last_modified = first.last_modified.clone();
    // A category removed on one side is kept while the other put products in it
    let used: Vec<String> = state.stock.iter().map(|s| s.cat.clone()).collect();
    for name in used {
        if !state.categories.iter().any(|c| c.name == name)
            && let Some(category) = first
                .categories
                .iter()
                .chain(&second.categories)
                .find(|c| c.name == name)
        {
            state.categories.push(category.clone());
        }
    }
    state.migrate();
    Ok(state)
}

pub fn split(base: &Value, local: &AppState, remote: &AppState) -> Result<Split, String> {
    let mut conflicts = Vec::new();
    let outcome = walk(
        Some(base),
        Some(&canonical(local)?),
        Some(&canonical(remote)?),
        &mut Vec::new(),
        &mut conflicts,
    );
    Ok(Split {
        local: rebuild(&outcome.local.unwrap_or_default(), local, remote)?,
        remote: rebuild(&outcome.remote.unwrap_or_default(), local, remote)?,
        base: outcome.base.unwrap_or_default(),
        conflicts,
    })
}

/// Sets the value found at `path`, or removes it.
pub fn patch(target: &mut Value, path: &[String], value: Option<&Value>) {
    let Some((key, rest)) = path.split_first() else {
        return;
    };
    let Some(map) = target.as_object_mut() else {
        return;
    };
    if !rest.is_empty() {
        if let Some(child) = map.get_mut(key) {
            patch(child, rest, value);
        }
    } else if let Some(value) = value {
        map.insert(key.clone(), value.clone());
    } else {
        map.remove(key);
    }
}

pub fn patch_state(
    state: &AppState,
    path: &[String],
    value: Option<&Value>,
) -> Result<AppState, String> {
    let mut compared = canonical(state)?;
    patch(&mut compared, path, value);
    rebuild(&compared, state, state)
}

/// True when a product, a wish or another entry of `before` is missing from `after`.
pub fn removes(before: &AppState, after: &AppState) -> bool {
    let (Ok(before), Ok(after)) = (canonical(before), canonical(after)) else {
        return true;
    };
    LISTS.iter().any(|name| {
        before[*name]
            .as_object()
            .is_some_and(|list| list.keys().any(|key| after[*name].get(key).is_none()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::data::StockItem;

    type Outcome = Result<(), String>;

    fn item(name: &str, qty: i32) -> StockItem {
        StockItem {
            name: name.into(),
            cat: "Stock".into(),
            qty,
            obj: 5,
            tolerance: None,
        }
    }

    fn state(items: &[(&str, i32)]) -> AppState {
        let mut state = AppState::with_defaults();
        state.stock = items.iter().map(|(n, q)| item(n, *q)).collect();
        state
    }

    fn stock(state: &AppState) -> Vec<(&str, i32)> {
        state
            .stock
            .iter()
            .map(|i| (i.name.as_str(), i.qty))
            .collect()
    }

    #[test]
    fn changes_from_both_sides_are_kept() -> Outcome {
        let base = canonical(&state(&[("Rice", 1), ("Milk", 2), ("Salt", 1)]))?;
        let mut local = state(&[("Rice", 3), ("Milk", 2), ("Salt", 1)]);
        local.wish_add("Kettle");
        let remote = state(&[("Rice", 1), ("Milk", 4), ("Tea", 1)]);
        let parts = split(&base, &local, &remote)?;
        assert!(parts.conflicts.is_empty());
        assert_eq!(stock(&parts.local), [("Rice", 3), ("Milk", 4), ("Tea", 1)]);
        assert_eq!(stock(&parts.remote), stock(&parts.local));
        assert_eq!(parts.remote.wishlist, ["Kettle"]);
        assert_eq!(parts.base, canonical(&parts.local)?);
        Ok(())
    }

    #[test]
    fn the_same_value_changed_twice_stays_on_each_side_until_chosen() -> Outcome {
        let base = canonical(&state(&[("Rice", 1)]))?;
        let (local, remote) = (state(&[("Rice", 3)]), state(&[("Rice", 7)]));
        let parts = split(&base, &local, &remote)?;
        assert_eq!(stock(&parts.local), [("Rice", 3)]);
        assert_eq!(stock(&parts.remote), [("Rice", 7)]);
        assert_eq!(parts.base, base);
        let [conflict] = parts.conflicts.as_slice() else {
            return Err("one conflict expected".into());
        };
        assert_eq!(
            conflict.parts(),
            ("stock", vec!["Stock", "Rice"], Some("qty"))
        );
        let taken = patch_state(&parts.local, &conflict.path, conflict.remote.as_ref())?;
        assert_eq!(stock(&taken), [("Rice", 7)]);
        Ok(())
    }

    #[test]
    fn a_removal_against_an_edit_is_asked() -> Outcome {
        let base = canonical(&state(&[("Rice", 1)]))?;
        let parts = split(&base, &state(&[]), &state(&[("Rice", 2)]))?;
        assert!(parts.local.stock.is_empty());
        assert_eq!(stock(&parts.remote), [("Rice", 2)]);
        assert_eq!(parts.conflicts.len(), 1);
        assert!(parts.conflicts[0].local.is_none());
        Ok(())
    }

    #[test]
    fn entries_sharing_a_name_and_wish_details_survive() -> Outcome {
        let mut both = state(&[("Rice", 1), ("Rice", 2)]);
        both.wish_add("Kettle");
        both.wish_details.insert(
            "Kettle".into(),
            crate::domain::data::WishDetails {
                qty: 2,
                ..Default::default()
            },
        );
        let parts = split(&canonical(&both)?, &both, &both)?;
        assert_eq!(stock(&parts.local), [("Rice", 1), ("Rice", 2)]);
        assert_eq!(parts.local.wish_details, both.wish_details);
        assert!(!removes(&both, &parts.local));
        assert!(removes(&both, &state(&[("Rice", 1)])));
        Ok(())
    }

    #[test]
    fn a_category_removed_on_one_side_stays_while_the_other_uses_it() -> Outcome {
        let base = canonical(&state(&[]))?;
        let mut local = state(&[]);
        local.categories.retain(|c| c.name != "Stock");
        let parts = split(&base, &local, &state(&[("Rice", 1)]))?;
        assert!(parts.local.categories.iter().any(|c| c.name == "Stock"));
        assert_eq!(stock(&parts.local), [("Rice", 1)]);
        Ok(())
    }
}
