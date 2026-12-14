fn main() -> Result<(), Box<dyn std::error::Error>> {
    slint_build::compile("ui/main.slint")?;
    windows_resources()?;
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-lib=camera2ndk");
        println!("cargo:rustc-link-lib=mediandk");
        println!("cargo:rustc-link-lib=nativewindow");
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn windows_resources() -> std::io::Result<()> {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    println!("cargo:rustc-link-arg-bins=/SUBSYSTEM:WINDOWS");
    println!("cargo:rustc-link-arg-bins=/ENTRY:mainCRTStartup");
    let icon = std::path::Path::new("assets/Oxyshop_icon.ico");
    if icon.exists() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/Oxyshop_icon.ico");
        res.compile()?;
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn windows_resources() -> std::io::Result<()> {
    Ok(())
}
