## Building from source
### Android
Requires the Android SDK and NDK, a JDK (`JAVA_HOME`) and cargo-apk2.
* cargo install cargo-apk2
* Set `CARGO_APK_RELEASE_KEYSTORE` and `CARGO_APK_RELEASE_KEYSTORE_PASSWORD`
* cargo apk2 build --release --lib
### Linux64, Windows
* cargo build --features="desktop"