<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/Oxyshop_dark.png">
    <img src="assets/Oxyshop_light.png" alt="Oxyshop" width="320">
  </picture>
</p>

<h3 align="center">Rust portable GUI inventory management app with specific purpose on food shopping</h3>

<p align="center">
  <a href="https://github.com/Promethyxx/Oxyshop/actions/workflows/oxyshop_ci.yml"><img src="https://github.com/Promethyxx/Oxyshop/actions/workflows/oxyshop_ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/Promethyxx/Oxyshop/actions/workflows/oxyshop_fuzz.yml"><img src="https://github.com/Promethyxx/Oxyshop/actions/workflows/oxyshop_fuzz.yml/badge.svg" alt="Fuzz"></a>
  <a href="https://github.com/Promethyxx/Oxyshop/actions/workflows/oxyshop_coverage_and_scorecard.yml"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FPromethyxx%2FOxyshop%2Fbadges%2Fcoverage.json" alt="Coverage"></a>
  <a href="https://www.bestpractices.dev/projects/18471"><img src="https://www.bestpractices.dev/projects/18471/badge" alt="OpenSSF Best Practices"></a>
  <a href="https://scorecard.dev/viewer/?uri=github.com/Promethyxx/Oxyshop"><img src="https://api.scorecard.dev/projects/github.com/Promethyxx/Oxyshop/badge" alt="OpenSSF Scorecard"></a>
</p>

<p align="center">
  <a href="https://github.com/Promethyxx/Oxyshop/releases"><img src="https://img.shields.io/github/v/release/Promethyxx/Oxyshop" alt="Release"></a>
  <a href="https://github.com/Promethyxx/Oxyshop/releases"><img src="https://img.shields.io/badge/platforms-Android%20%7C%20Linux%20%7C%20macOS%20%7C%20Windows-lightgrey" alt="Platforms"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2FPromethyxx%2FOxyshop%2FHEAD%2FCargo.toml&query=%24.package%5B%27rust-version%27%5D&suffix=%2B&label=rust&color=orange" alt="Rust"></a>
  <a href="LICENSE.MD"><img src="https://img.shields.io/badge/license-GPL--3.0-blue.svg" alt="License"></a>
</p>

<p align="center">
  <a href="https://github.com/Promethyxx/Oxyshop/issues"><img src="https://img.shields.io/badge/testers-wanted-brightgreen" alt="Testers wanted"></a>
</p>

<details>
<summary><b>Languages</b> (28)</summary>
<br>
<table align="center">
  <tr>
    <td align="center">English</td>
    <td align="center">Français</td>
    <td align="center">Deutsch</td>
    <td align="center">Español</td>
    <td align="center">Italiano</td>
  </tr>
  <tr>
    <td align="center">Nederlands</td>
    <td align="center">Polski</td>
    <td align="center">Português (Brasil)</td>
    <td align="center">Türkçe</td>
    <td align="center">Русский</td>
  </tr>
  <tr>
    <td align="center">Українська</td>
    <td align="center">简体中文</td>
    <td align="center">日本語</td>
    <td align="center">한국어</td>
    <td align="center">ไทย</td>
  </tr>
  <tr>
    <td align="center">Tiếng Việt</td>
    <td align="center">Bahasa Indonesia</td>
    <td align="center">Tagalog</td>
    <td align="center">हिन्दी</td>
    <td align="center">বাংলা</td>
  </tr>
  <tr>
    <td align="center">मराठी</td>
    <td align="center">தமிழ்</td>
    <td align="center">తెలుగు</td>
    <td align="center">አማርኛ</td>
    <td align="center">Hausa</td>
  </tr>
  <tr>
    <td align="center">Kiswahili</td>
    <td align="center">Naijá</td>
    <td align="center">Slovenščina</td>
  </tr>
</table>
</details>

Roadmap: [ROADMAP.MD](ROADMAP.MD)

Usage: [USAGE.md](USAGE.md) · Build: [BUILD.md](BUILD.md) · Privacy: [PRIVACY.md](PRIVACY.md)

## Screenshots

<p align="center">
  <img src="assets/screenshots/Oxyshop_en_1.png" alt="Stock, dark theme" width="49%">
</p>
<p align="center">
  <img src="assets/screenshots/Oxyshop_en_2.png" alt="Shopping list, light theme" width="49%">
</p>
<p align="center">
  <img src="assets/screenshots/Oxyshop_en_3.png" alt="Meals menu, dark theme" width="49%">
</p>

## Features

- Stock by category, with counters for items in stock, low and missing, and a target quantity per item
- Expiry dates with reminders, and expiry date reading with the camera (Android)
- Resizable home-screen widgets for expiring items and the shopping list (Android)
- Shopping list: checking an item as purchased adds it to your stock, and you can add items that are not in the stock
- Print the whole stock as a PDF
- CSV and xlsx import and export
- Wishlist and meals menu
- Local JSON storage, with optional synchronization through WebDAV, Nextcloud, Dropbox, Google Drive or OneDrive
- Sync passwords and tokens kept in the system keystore
- 28 languages, light and dark themes, adjustable font size

## Quick Start

1. Download the latest release from [Releases](https://github.com/Promethyxx/Oxyshop/releases)

   On Windows, Oxyshop is also on the [Microsoft Store](https://apps.microsoft.com/detail/9PL4QC0MDP6B): `winget install 9PL4QC0MDP6B --source msstore`

   On Windows, Oxyshop can also be installed with [Scoop](https://scoop.sh):

   ```powershell
   scoop bucket add promethyxx https://github.com/Promethyxx/scoop-bucket
   scoop install promethyxx/oxyshop
   ```
2. Run the executable - no installation needed
3. Set up your profile, it will be stored in a JSON
4. You can import or export JSON profile

Tips:

- Sync is optional: the app works fully offline, locally or through a drive or WebDAV
- Import and export let you move a profile between devices or share it

---
