#![no_main]
#![allow(dead_code)]

#[macro_use]
#[path = "../../src/i18n.rs"]
mod i18n;
#[path = "../../src/categories.rs"]
mod categories;
#[path = "../../src/data.rs"]
mod data;
#[path = "../../src/dates.rs"]
mod dates;
#[path = "../../src/expiry.rs"]
mod expiry;
#[path = "../../src/wishlist.rs"]
mod wishlist;

use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    let today = expiry::from_iso("2027-01-01").unwrap_or_default();
    expiry::parse_date(text, today);
    dates::extract(text, today);
    data::Tolerance::parse(text, 0);
    let mut fields = text.splitn(5, '\n');
    let mut field = || fields.next().unwrap_or("");
    let (price, qty, shop, style, urgency) = (field(), field(), field(), field(), field());
    if let Some(details) = wishlist::parse_details(price, qty, shop, style, urgency) {
        details.price_cents.map(wishlist::format_price);
    }
});
