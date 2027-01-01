use super::config::Config;
use crate::domain::profiles;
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

/// `Documents/oxyshop` on Windows and Linux, otherwise (macOS, or no usable
/// documents folder) the user's data directory.
#[cfg(not(target_os = "android"))]
pub fn app_dir() -> PathBuf {
    // Each test thread gets its own folder, never the one holding real data
    if cfg!(test) {
        let name = format!(
            "oxyshop_test_{}_{:?}",
            std::process::id(),
            std::thread::current().id()
        );
        return std::env::temp_dir().join(name);
    }
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        if cfg!(feature = "screenshots") {
            let dir = std::env::temp_dir().join("oxyshop_screenshots");
            let _ = std::fs::remove_dir_all(&dir);
            let _ = std::fs::create_dir_all(&dir);
            return dir;
        }
        let local = data_dir();
        if cfg!(target_os = "macos") {
            return local;
        }
        let old = old_dir().unwrap_or_else(|| local.clone());
        match dirs::document_dir() {
            Some(documents) => move_to_documents(&old, documents.join("oxyshop")),
            None => old,
        }
    })
    .clone()
}

#[cfg(not(target_os = "android"))]
fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("oxyshop")
}

/// Where earlier versions kept their files: `oxyshop_config` next to the
/// executable (portable use), or the user's data directory.
#[cfg(not(target_os = "android"))]
fn old_dir() -> Option<PathBuf> {
    let portable = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("oxyshop_config")));
    portable
        .into_iter()
        .chain([data_dir()])
        .find(|dir| has_files(dir))
}

/// The configuration file of an earlier version, when it was not this one.
/// Keystore entries are named after it.
pub(super) fn old_config_path() -> Option<PathBuf> {
    #[cfg(any(target_os = "android", target_os = "macos"))]
    {
        None
    }
    #[cfg(not(any(target_os = "android", target_os = "macos")))]
    {
        old_dir()
            .filter(|dir| !cfg!(test) && *dir != app_dir())
            .map(|dir| dir.join("config.json"))
    }
}

/// Copy once what is in `old`, and stay there if that cannot be done.
#[cfg(not(target_os = "android"))]
fn move_to_documents(old: &std::path::Path, new: PathBuf) -> PathBuf {
    if has_files(&new) {
        return new;
    }
    if !has_files(old) {
        return if is_writable(&new) {
            new
        } else {
            old.to_path_buf()
        };
    }
    // Renamed once complete, so that a partial copy is never taken for the data
    let partial = new.with_extension("partial");
    let copied = copy_folder(old, &partial).and_then(|()| {
        // Only an empty folder can be in the way, and it may not exist
        let _ = std::fs::remove_dir(&new);
        std::fs::rename(&partial, &new)
    });
    match copied {
        Ok(()) => new,
        Err(e) => {
            eprintln!("data folder: {e}");
            old.to_path_buf()
        }
    }
}

#[cfg(not(target_os = "android"))]
fn has_files(dir: &std::path::Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some())
}

#[cfg(not(target_os = "android"))]
fn copy_folder(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
fn is_writable(dir: &std::path::Path) -> bool {
    let probe = dir.join(".write_test");
    let ok = std::fs::create_dir_all(dir).is_ok() && std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

/// Root data directory. On desktop: `app_dir` unless data_dir is set.
pub(super) fn base_dir(cfg: &Config) -> PathBuf {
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

pub(super) fn backup_dir(cfg: &Config) -> PathBuf {
    base_dir(cfg).join("backup")
}

pub(super) fn data_path(cfg: &Config) -> PathBuf {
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

pub fn log_path() -> PathBuf {
    config_path().with_file_name("oxyshop.log")
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;

    #[test]
    fn old_files_are_copied_once() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("oxyshop_test_move_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (old, new) = (root.join("old"), root.join("new"));
        std::fs::create_dir_all(old.join("backup"))?;
        std::fs::create_dir_all(&new)?;
        std::fs::write(old.join("config.json"), "first")?;
        std::fs::write(old.join("backup").join("a.json"), "a")?;

        assert_eq!(move_to_documents(&old, new.clone()), new);
        assert_eq!(
            std::fs::read_to_string(new.join("backup").join("a.json"))?,
            "a"
        );

        std::fs::write(old.join("config.json"), "second")?;
        assert_eq!(move_to_documents(&old, new.clone()), new);
        assert_eq!(std::fs::read_to_string(new.join("config.json"))?, "first");
        std::fs::remove_dir_all(&root)
    }
}
