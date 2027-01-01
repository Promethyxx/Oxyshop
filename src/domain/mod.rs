//! The data and its rules, without any interface.

pub mod categories;
pub mod data;
#[cfg(any(target_os = "android", test, fuzzing))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub mod dates;
pub mod expiry;
pub mod merge;
pub mod profiles;
#[cfg(any(target_os = "android", target_os = "windows", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub mod reminder;
pub mod stock;
pub mod wishlist;
