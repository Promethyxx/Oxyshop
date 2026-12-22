# Building from source

## Android (arm64, Android 12+)
Requires the Android SDK and NDK, a JDK (`JAVA_HOME`), the Kotlin compiler (`KOTLIN_HOME`, the folder that contains `bin/kotlinc`) and cargo-apk2.
* cargo install cargo-apk2 --locked
* Set `CARGO_APK_OXYSHOP_KEYSTORE` and `CARGO_APK_OXYSHOP_KEYSTORE_PASSWORD`
* cargo apk2 build --profile oxyshop --lib

The APK is written to `target/oxyshop/apk/`. The CI builds with `--release` and the `ANDROID_KEYSTORE` (base64) and `ANDROID_STORE_PASSWORD` repository secrets.

## Linux x64, Windows x64, macOS ARM64
* cargo build

## Fuzzing
Requires Rust nightly, on Linux.
* cargo install cargo-fuzz --locked
* cargo +nightly fuzz run data
* cargo +nightly fuzz run input

On GitHub, run the `Oxyshop Fuzz` workflow manually.
