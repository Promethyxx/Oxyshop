#![no_main]
#![allow(dead_code)]

#[macro_use]
#[path = "../../src/i18n.rs"]
mod i18n;
#[path = "../../src/categories.rs"]
mod categories;
#[path = "../../src/data.rs"]
mod data;
#[path = "../../src/expiry.rs"]
mod expiry;
#[path = "../../src/profiles.rs"]
mod profiles;

use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    profiles::parse_index(text);
    let Ok(mut state) = serde_json::from_str::<data::AppState>(text) else {
        return;
    };
    let today = expiry::from_iso("2027-01-01").unwrap_or_default();
    state.expiry_migrate();
    let products: Vec<(String, String)> = state
        .expiry
        .iter()
        .map(|e| (e.cat.clone(), e.name.clone()))
        .collect();
    for (cat, name) in &products {
        state.expiry_dated(cat, name);
        state.expiry_consume(cat, name, 1);
        state.expiry_trim(cat, name, 1);
        state.expiry_cover(cat, name);
    }
    state.expiry_remove_expired(today);
    let _ = serde_json::to_string(&state);
});
