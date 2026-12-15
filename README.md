<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/Oxyshop_dark.png">
    <img src="assets/Oxyshop_light.png" alt="Oxyshop" width="320">
  </picture>
</p>

<h3 align="center">Rust portable GUI inventory management app with specific purpose on food shopping</h3>

<p align="center">
  <a href="https://github.com/Promethyxx/Oxyshop/releases"><img src="https://img.shields.io/github/v/release/Promethyxx/Oxyshop" alt="Release"></a>
  <a href="https://github.com/Promethyxx/Oxyshop/releases"><img src="https://img.shields.io/github/downloads/Promethyxx/Oxyshop/total" alt="Downloads"></a>
  <a href="LICENSE.MD"><img src="https://img.shields.io/badge/license-GPL--3.0-blue.svg" alt="License"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/rust-2024%20edition-orange.svg" alt="Rust"></a>
</p>

- **Platforms:** `Android` · `Linux x64` · `Windows x64`
- **Languages:** English · French · Amharic · Bengali · Chinese (Simplified) · Dutch · German · Hausa · Hindi · Indonesian · Italian · Japanese · Korean · Marathi · Nigerian Pidgin · Polish · Portuguese (Brazil) · Russian · Spanish · Swahili · Tagalog · Tamil · Telugu · Thai · Turkish · Ukrainian · Vietnamese

Build: [BUILD.md](BUILD.md) · Privacy: [PRIVACY.md](PRIVACY.md)

## Screenshots

<p align="center">
  <img src="assets/screenshots/oxyshop_dark_1.png" alt="Stock, dark theme" width="49%">
</p>
<p align="center">
  <img src="assets/screenshots/oxyshop_light_2.png" alt="Shopping list, light theme" width="49%">
</p>

## Features

- Stock by category, with counters for items in stock, low and missing, and a target quantity per item
- Expiry dates with reminders, and expiry date reading with the camera (Android)
- Resizable home-screen widgets for expiring items and the shopping list (Android)
- Shopping list: checking an item as purchased adds it to your stock
- Wishlist and meals menu
- Local JSON storage, with optional synchronization through WebDAV, Nextcloud, Dropbox or Google Drive
- Sync passwords and tokens kept in the system keystore
- 27 languages, light and dark themes, adjustable font size

## Quick Start

1. Download the latest release from [Releases](https://github.com/Promethyxx/Oxyshop/releases)
2. Run the executable - no installation needed
3. Set up your profile, it will be stored in a JSON
4. You can import or export JSON profile

Tips:

- Sync is optional: the app works fully offline, locally or through a drive or WebDAV
- Import and export let you move a profile between devices or share it

---
# Roadmap

## 🟢 IN PROGRESS
- MS Store release
### chore:
- Add languages: Arabic, Egyptian Arabic, Iranian Persian, Urdu
### feat:
- Native cloud storage integrations: OneDrive, iCloud, MEGA, pCloud, Proton Drive
- Support for Open Food Facts barcodes
## 🟡 NEXT

- WinGet release
## 🔵 LATER
### ci:
- Automate WinGet, MS Store updates through CI
---
