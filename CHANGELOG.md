## [3.3.1] - 2026-12-24

### 🐛 Bug Fixes

- *(ui)* Move the wishlist add bar below the list
## [3.3.0] - 2026-12-23

### 🚀 Features

- *(stock)* Print the whole stock as a PDF
- *(ui)* Move the tab bar to the top and put JSON export and import on separate rows
- *(config)* Import and export CSV and xlsx files
- *(shopping)* Add items that are not in the stock

### 📚 Documentation

- Add roadmap link to README

### ⚙️ Miscellaneous Tasks

- *(release)* 3.3.0
## [3.2.0] - 2026-12-22

### 🚀 Features

- *(stock)* Show short expiry date and red quantities on rows

### 🐛 Bug Fixes

- *(stock)* Center the expiry date and keep the target grey
- *(stock)* Green quantity when target is met and no amber dates
- *(stock)* Match the date size to the product name

### 📚 Documentation

- Changelog update

### ⚙️ Miscellaneous Tasks

- *(release)* 3.2.0
## [3.1.3] - 2026-12-21

### 🐛 Bug Fixes

- *(expiry)* Prevent overflow on huge quantities
- *(sync)* Refuse plain HTTP outside the local machine

### 📚 Documentation

- Update README badges, languages and image paths
- Require tests for new functionality
- Add usage documentation and OpenSSF badge

### 🚜 Refactor

- Connect the interface callbacks in one function

### 🎨 Styling

- *(cargo)* Sort dependencies alphabetically

### 🧪 Testing

- Add on-demand fuzz targets for data and input parsing
- Keep tests away from user data and the system keystore
- Cover interface actions and synchronisation
- Cover profiles, settings, reminders and multi-device sync

### ⚙️ Miscellaneous Tasks

- Add manual OpenSSF Scorecard workflow and badge
- Pin actions by SHA and limit write permissions
- Update deps
- Add test coverage and badge
## [3.1.2] - 2026-12-20

### 🚀 Features

- *(dev)* Add screenshots feature to capture every language
- *(dev)* Use demo data in an isolated folder for screenshots

### 🐛 Bug Fixes

- *(ui)* Select winit backend before setting xdg app id

### 📚 Documentation

- Update roadmap
- Update ROADMAP
- Update ROADMAP
- *(readme)* Rename screenshots

### 🎨 Styling

- Apply cargo fmt
## [3.1.0] - 2026-12-19

### 🚀 Features

- *(onedrive)* Sync through the app folder of a OneDrive

### 📚 Documentation

- Mention OneDrive sync
- Update changelog

### 🎨 Styling

- Apply cargo fmt

### ⚙️ Miscellaneous Tasks

- Bump version to 3.1.0
## [3.0.0] - 2026-12-17

### 🚀 Features

- *(storage)* Keep data in the documents folder on Windows and Linux
- *(cloud)* [**breaking**] Keep remote data and backups in an oxyshop folder and show its path

### 📚 Documentation

- Extract roadmap from README and add ROADMAP.MD
- Update ROADMAP

### ⚙️ Miscellaneous Tasks

- Bump version to 2.5.0
- Bump version to 3.0.0

### 💼 Other

- Declare the minimum Rust version 1.100
## [2.4.3] - 2026-12-16

### 🐛 Bug Fixes

- *(msix)* Declare only en-us and fr-fr like Oxycash
## [2.4.2] - 2026-12-16

### 🐛 Bug Fixes

- *(msix)* Declare only Windows-supported resource languages
## [2.4.1] - 2026-12-15

### 🚀 Features

- *(i18n)* Add 12 languages and sort the picker by English name

### 🐛 Bug Fixes

- *(storage)* Write profile, config and backups atomically with .bak fallback
- *(storage)* Gate desktop-only re-exports on Android

### 📚 Documentation

- *(readme)* Update language roadmap

### 🚜 Refactor

- *(storage)* Split into paths, config, local and sync modules

### 🧪 Testing

- *(storage)* Cover atomic writes, .bak fallback, backup rotation and sync marker

### ⚙️ Miscellaneous Tasks

- *(msix)* Generate manifest languages from i18n/*.toml
- *(cargo)* Add package description, repository, readme and publish = false
- *(release)* Bump version to 2.4.1
- Update Cargo.lock
## [2.4.0] - 2026-12-14

### 🚀 Features

- Turn the wishlist into a sortable table with style and urgency views
- Add profiles and a data reset button to Config

### 🚜 Refactor

- Move all translations to per-language TOML files
## [2.3.0] - 2026-12-14

### 🚀 Features

- Add macOS support
- Version the Nextcloud User-Agent

### 🐛 Bug Fixes

- Clippy warnings in the Android-only code

### 📚 Documentation

- Update README
- Changelog 2.2.2, README quick start, commit convention

### 🎨 Styling

- Apply rustfmt

### ⚙️ Miscellaneous Tasks

- Add checks and on-demand Flatpak and DMG workflows
- Trigger the checks on pull requests
- Pass the Android keystore password through environment variables
- Translate code comments and log messages to English
- Fix Android signing variable names
- Bump version to 2.3.0
## [2.2.2] - 2026-12-12

### 📚 Documentation

- Update changelog
## [2.2.1] - 2026-12-12

### ⚙️ Miscellaneous Tasks

- Install cargo-apk2 from crates.io
- *(release)* 2.2.1
## [2.2.0] - 2026-12-11

### 🚀 Features

- Add custom categories
- Remove expired products from stock
- Add expiry tolerance per product
- Add wishlist tab
- Add Nextcloud browser sign-in
- Add five languages and a language selector
- Add 7 languages
- Store WebDAV passwords in the system keystore
- Add Dropbox sync
- Add Google Drive sync

### 🐛 Bug Fixes

- Language

### 📚 Documentation

- Update privacy policy for keystore, Dropbox and Google Drive
- Add BUILD.md, update README
- Update BUILD.md
- Update README
- Use relative BUILD and license links, fix typos
- Update README
- Add screenshots, features and badges to README
- Add screenshots

### ⚙️ Miscellaneous Tasks

- Install cargo-apk2 from fork with receiver support

### 💼 Other

- Add oxyshop cargo profile for local release signing and anndroid sdk version 28 >31
## [2.1.0] - 2026-12-08

### 🚀 Features

- Merge expiry into stock

### 🎨 Styling

- Match Oxycash header title
- Match Oxycash header title
## [2.0.0] - 2026-12-07

### 🚀 Features

- Add notification for windows

### 📚 Documentation

- README
- Update Changelog

### ⚙️ Miscellaneous Tasks

- Update title in window
- Replace logo with transparent round version
- Update assets
- Update
- Update flatpak
- Add license to cargo
- Update ocr to jiff 1.1
- Update deps
- Update notify for windows

### 💼 Other

- Update deps and code for jiff 1
## [1.1.2] - 2026-11-28

### 🐛 Bug Fixes

- Unexpected Behavior Shopping

### 📚 Documentation

- Update README roadmap
- Rename CONTRIBUTING.md
- Update README roadmap
- Add SECURITY.md
- Update README roadmap
- Update README roadmap
- Update README roadmap
- Update README roadmap
- Update README roadmap

### ⚙️ Miscellaneous Tasks

- Add git-cliff config
- Use NDK 30 and set ANDROID_NDK_ROOT
- Replace chrono with jiff
- Update target_sdk_version to 37
- Update target_sdk_version to 37
- Release 1.1.2
- Add deny.toml
- Fix sdk
- Update scan format
