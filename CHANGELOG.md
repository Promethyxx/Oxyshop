## [3.4.2] - 2027-01-01

### 🐛 Bug Fixes

- *(sync)* Keep the cloud reference when its token is replaced

### 🚜 Refactor

- Split the sources into domain, sync and app modules
- *(app)* Redraw the views from one place
- *(ui)* Move the category and wish modals into globals
- *(storage)* Split the configuration into servers and preferences
- Type the exchange errors and keep them in a log file

## [3.4.1] - 2026-12-31

### 🚀 Features

- *(i18n)* Add Slovenian

### 🐛 Bug Fixes

- *(ui)* Align rows, search bar, checkboxes and header
- *(ui)* Align the wishlist margins with the other tabs

### 📚 Documentation

- Add Scoop installation instructions
- *(readme)* Update screenshots

### 🚜 Refactor

- *(android)* Port the Java classes to Kotlin
- Move the application into the library crate
- *(sync)* Describe the cloud providers in one place
- Group locking, saving and redrawing in one helper
- *(ui)* Give each view its own global store
- *(stock)* Designate products by category and name
- *(stock)* Remove the unreachable stock import and export

### ⚙️ Miscellaneous Tasks

- Pass the Android keystore and password without writing them in the checkout
- *(deny)* Ignore RUSTSEC-2026-0724 until zbus 6.9 is usable
- Update the Scoop manifest on release
- *(screenshots)* Capture three tabs per language
- *(checks)* Run Clippy on macOS
- *(flatpak)* Use the desktop and metainfo files from assets

## [3.4.0] - 2026-12-26

### 🚀 Features

- *(sync)* Merge changes from several devices and ask on conflicts
- *(android)* Import a file chosen with the system file picker

### 🐛 Bug Fixes

- *(storage)* Keep saving data when local backup is off
- *(sync)* Fail the connection test on refused credentials
- *(sync)* Upload from one thread, wait for it on close and show failures
- *(import)* Ask before importing and back up the current data
- *(android)* Back up at the first start of each day
- *(stock)* Refuse a second product with the same name in a category
- *(config)* Keep an unreadable settings file instead of overwriting it
- *(android)* Export to the Download folder
- *(shopping)* Keep a ticked product listed so it can be unticked
- *(flatpak)* Only ask for the Documents folder
- *(config)* Tell the user when the settings cannot be saved
- *(config)* Make the settings file readable by its owner only
- *(import)* Limit the size of imported and downloaded files
- *(export)* Stop CSV cells from being read as formulas
- *(backup)* Keep 30 backups on the server and report failed ones
- *(import)* Redraw the menu after an import

### ⚡ Performance

- *(sync)* Show the local data at startup and read the servers afterwards

### 🚜 Refactor

- *(stock)* Move the stock and shopping rules out of the callbacks

### ⚙️ Miscellaneous Tasks

- Merge coverage and Scorecard workflows
- Run fuzz, coverage and Scorecard weekly
- Build the releases with the locked dependencies
- Publish checksums and provenance attestations with the releases
- *(i18n)* Write logs and comments in English and translate the invalid URL error
## [3.3.1] - 2026-12-24

### 🐛 Bug Fixes

- *(ui)* Move the wishlist add bar below the list

### 📚 Documentation

- *(changelog)* List the commits that predate the convention
- Update roadmap and list the Microsoft Store, PDF and spreadsheet features
## [3.3.0] - 2026-12-23

### 🚀 Features

- *(stock)* Print the whole stock as a PDF
- *(ui)* Move the tab bar to the top and put JSON export and import on separate rows
- *(config)* Import and export CSV and xlsx files
- *(shopping)* Add items that are not in the stock

### 📚 Documentation

- Add roadmap link to README
## [3.2.0] - 2026-12-22

### 🚀 Features

- *(stock)* Show short expiry date and red quantities on rows

### 🐛 Bug Fixes

- *(stock)* Center the expiry date and keep the target grey
- *(stock)* Green quantity when target is met and no amber dates
- *(stock)* Match the date size to the product name

### 📚 Documentation

- Changelog update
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

### 🐛 Bug Fixes

- Start with an empty app and translate built-in categories

### 📚 Documentation

- Update changelog
## [2.2.1] - 2026-12-12

### 🐛 Bug Fixes

- Replace tab icons missing on Windows

### ⚙️ Miscellaneous Tasks

- Install cargo-apk2 from crates.io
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
- *(android)* [**breaking**] Add expiry and shopping home-screen widgets, require Android 12

### 🐛 Bug Fixes

- Language

### 📚 Documentation

- Update privacy policy for keystore, Dropbox and Google Drive
- Add BUILD.md, update README
- Update BUILD.md
- Update README
- Use relative BUILD and license links, fix typos
- Add screenshots, features and badges to README
- Add screenshots

### ⚙️ Miscellaneous Tasks

- Add oxyshop cargo profile for local release signing and anndroid sdk version 28 >31
- Install cargo-apk2 from fork with receiver support
## [2.1.0] - 2026-12-08

### 🚀 Features

- Merge expiry into stock

### 🐛 Bug Fixes

- Use the user data directory when the app folder is read-only

### 🎨 Styling

- Match Oxycash header title

### ⚙️ Miscellaneous Tasks

- Build MSIX package for the Microsoft Store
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
- Use cargo-ap2 instead of cargo apk
- Update notify for windows

### 💼 Other

- Update deps and code for jiff 1
## [1.1.2] - 2026-11-28

### 🚀 Features

- Add camera scan
- Add option to disable tabs

### 🐛 Bug Fixes

- Unexpected Behavior Shopping

### 📚 Documentation

- Update README roadmap
- Rename CONTRIBUTING.md
- Add SECURITY.md

### ⚙️ Miscellaneous Tasks

- Ci
- Build wrong folder
- Add git-cliff config
- Use NDK 30 and set ANDROID_NDK_ROOT
- Replace chrono with jiff
- Update target_sdk_version to 37
- Release 1.1.2
- Add deny.toml
- Fix sdk
- Update scan format
## [1.0.2] - 2026-11-08

### 🚀 Features

- Add expiration tab

### ⚙️ Miscellaneous Tasks

- Rename ci and warning deletion for android
## [0.8.3] - 2026-10-13

### 📚 Documentation

- README
## [0.8.2] - 2026-10-12

### 📚 Documentation

- README

### ⚙️ Miscellaneous Tasks

- CI
## [0.8.1] - 2026-07-02

### ⚙️ Miscellaneous Tasks

- Androird manisfest
- Complete backup of 0.8.1 assets and ci sdk target 36

### 💼 Other

- Return to 0.8.1
## [0.9.2] - 2026-07-01

### ⚙️ Miscellaneous Tasks

- Ci and assets
## [0.9.1] - 2026-07-01

### ⚙️ Miscellaneous Tasks

- For ci

### 💼 Other

- Forget to rename in cargo
## [0.8.0] - 2026-07-01

### 📚 Documentation

- README

### ⚙️ Miscellaneous Tasks

- Ci
- Ci2
## [0.7.1] - 2026-06-25

### 📚 Documentation

- README
- Contributing and manifest

### ⚙️ Miscellaneous Tasks

- Assets
## [0.6.3] - 2026-05-30

### ⚙️ Miscellaneous Tasks

- Build.rs
- CI
- Android Sdk min 36 to 28
- CI2
## [0.6.2] - 2026-05-24

### 🐛 Bug Fixes

- Kinoite fix
- Build.rs fix android
- Build.rs fix linux

### 📚 Documentation

- README
- Licence

### ⚙️ Miscellaneous Tasks

- Assets
- Rename build

### 💼 Other

- First commit
- Oxyshop
