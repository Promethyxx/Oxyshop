use super::config::DavConfig;
use crate::profiles;
use std::path::PathBuf;

#[cfg(target_os = "android")]
static ANDROID_DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

#[cfg(target_os = "android")]
pub fn set_android_data_dir(path: PathBuf) {
    let _ = ANDROID_DATA_DIR.set(path);
}

#[cfg(target_os = "android")]
pub fn android_data_dir() -> PathBuf {
    local_dir()
}

#[cfg(target_os = "android")]
pub(super) fn local_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    if let Some(p) = ANDROID_DATA_DIR.get() {
        return p.clone();
    }
    dirs::data_local_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("oxyshop")
}

// ── Paths ─────────────────────────────────────────────────────────────────────

/// `oxyshop_config` next to the executable when it is writable (portable use),
/// otherwise the user's data directory (MSIX, Flatpak, Program Files).
#[cfg(not(target_os = "android"))]
pub fn app_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let portable = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|p| p.join("oxyshop_config")))
            .filter(|_| !cfg!(target_os = "macos"));
        match portable {
            Some(dir) if is_writable(&dir) => dir,
            _ => dirs::data_local_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("oxyshop"),
        }
    })
    .clone()
}

#[cfg(not(target_os = "android"))]
fn is_writable(dir: &std::path::Path) -> bool {
    let probe = dir.join(".write_test");
    let ok = std::fs::create_dir_all(dir).is_ok() && std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

/// Root data directory. On desktop: oxyshop_config/ next to the executable
/// unless data_dir is set.
pub(super) fn base_dir(cfg: &DavConfig) -> PathBuf {
    #[cfg(target_os = "android")]
    {
        let _ = cfg;
        if let Some(p) = ANDROID_DATA_DIR.get() {
            return p.clone();
        }
        PathBuf::from(".")
    }
    #[cfg(not(target_os = "android"))]
    {
        if !cfg.data_dir.trim().is_empty() {
            return PathBuf::from(cfg.data_dir.trim());
        }
        app_dir()
    }
}

pub(super) fn backup_dir(cfg: &DavConfig) -> PathBuf {
    base_dir(cfg).join("backup")
}

pub(super) fn data_path(cfg: &DavConfig) -> PathBuf {
    base_dir(cfg).join(profiles::data_file(&cfg.active_profile))
}

pub(super) fn config_path() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        local_dir().join("config.json")
    }
    #[cfg(not(target_os = "android"))]
    {
        app_dir().join("config.json")
    }
}
