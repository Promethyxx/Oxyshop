![Oxyshop Logo](assets/Oxyshop_dark.png)
[![License](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE.txt)
[![Rust](https://img.shields.io/badge/rust-2024%20edition-orange.svg)](https://www.rust-lang.org/)
# Oxyshop
## Rust portable GUI inventory management app with specific purpose on food shopping
---
## Languages supported
- English
- French
- German
- Spanish
- Italian
- Dutch
- Portuguese
- Turkish
- Russian
- Ukrainian
- Polish
- Chinese (Simplified)
- Japanese
- Korean
- Hindi
---
## Platforms
| Oxyshop | |
|:---|:---:|
| Android | ✅ |
| Linux x64 | ✅ |
| Windows x64 | ✅ |

---
## Building from source
### Android
Requires the Android SDK and NDK, a JDK (`JAVA_HOME`) and cargo-apk2.
* cargo install cargo-apk2
* Set `CARGO_APK_RELEASE_KEYSTORE` and `CARGO_APK_RELEASE_KEYSTORE_PASSWORD`
* cargo apk2 build --release --lib
### Linux64, Windows
* cargo build --features="desktop"
---
## Quick Start

1. Download the latest release from [Releases](../../releases)
2. Run the executable - no installation needed
3. Set up your profile, it will be stored in a JSON
4. You can import or export JSON profile
5. You can use it locally or through Webdav
6. Enjoy !
---
## License

This project is licensed under the GNU General Public License v3.0 — see Licenses.md for details.

---
## 🟢 IN PROGRESS
- feat:
  - notifications
## 🟡 NEXT
- WinGet release
## 🔵 LATER
- ci:  
  - Automate WinGet updates through CI pull requests
---