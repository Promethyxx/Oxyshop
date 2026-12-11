# Building from source

## Android (arm64, Android 12+)
Requires the Android SDK and NDK, a JDK (`JAVA_HOME`) and cargo-apk2.
* cargo install cargo-apk2 --locked
  (fork with `receiver` support for the home-screen widgets, until it lands upstream)
* Set `CARGO_APK_OXYSHOP_KEYSTORE` and `CARGO_APK_OXYSHOP_KEYSTORE_PASSWORD`
* cargo apk2 build --profile oxyshop --lib

The APK is written to `target/oxyshop/apk/`. The CI builds with `--release` and the `ANDROID_KEYSTORE` (base64) and `ANDROID_STORE_PASSWORD` repository secrets.

## Linux x64, Windows x64
* cargo build
