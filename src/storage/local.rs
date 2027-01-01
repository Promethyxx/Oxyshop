use super::config::Config;
use super::paths::{backup_dir, data_path};
use crate::domain::data::AppState;
use crate::domain::profiles;
use std::path::{Path, PathBuf};

// ── Local JSON ────────────────────────────────────────────────────────────────

pub(super) fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

pub(super) fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    replace(path, text, false)
}

/// Same, for a file only its owner may read.
pub(super) fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    replace(path, text, true)
}

fn replace(path: &Path, text: &str, private: bool) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = sibling(path, ".tmp");
    let written = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        #[cfg(unix)]
        if private {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        #[cfg(not(unix))]
        let _ = private;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

fn is_valid_json(text: &str) -> bool {
    serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok()
}

fn read_state(path: &Path) -> Option<AppState> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Renames data that cannot be read, so that the next save does not overwrite it.
fn set_aside_unreadable(path: &Path) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(text) if serde_json::from_str::<AppState>(&text).is_ok() => return None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        _ => {}
    }
    // The previous save is older than the sync reference, which would read it as removals
    let _ = std::fs::remove_file(sibling(path, ".sync"));
    let kept = sibling(path, &format!(".unreadable-{}", ts_filename()));
    if let Err(e) = std::fs::rename(path, &kept) {
        report!("local data: {e}");
        return None;
    }
    kept.file_name().map(|n| n.to_string_lossy().into_owned())
}

pub fn load_local(cfg: &Config) -> Option<AppState> {
    let path = data_path(cfg);
    if let Some(file) = set_aside_unreadable(&path) {
        report!("local data: unreadable, kept as {file}");
        crate::warn::data_lost(format!("⚠️ {}", t!("data_unreadable", file = file)));
    }
    let state = read_state(&path).or_else(|| read_state(&sibling(&path, ".bak")));
    if state.is_none() {
        // Without the data, the sync reference would read as everything having been removed
        let _ = std::fs::remove_file(sibling(&path, ".sync"));
    }
    state
}

pub fn save_local(cfg: &Config, state: &AppState) -> std::io::Result<()> {
    let path = data_path(cfg);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(state).map_err(std::io::Error::other)?;
    if let Ok(previous) = std::fs::read_to_string(&path)
        && is_valid_json(&previous)
    {
        let _ = std::fs::copy(&path, sibling(&path, ".bak"));
    }
    write_atomic(&path, &text)
}

// ── Backup ────────────────────────────────────────────────────────────────────

pub(super) fn ts_filename() -> String {
    jiff::ZonedDateTime::now()
        .strftime("%Y-%m-%d_%H%M%S")
        .to_string()
}

const BACKUP_SUFFIX_LEN: usize = "2026-01-01_000000.json".len();

pub(super) fn is_backup_of(file: &str, prefix: &str) -> bool {
    file.strip_prefix(prefix).is_some_and(|rest| {
        rest.len() == BACKUP_SUFFIX_LEN && rest.starts_with(|c: char| c.is_ascii_digit())
    })
}

/// Local backup, keeping the 30 most recent. False when it was wanted and could not be written.
pub fn backup_local_fn(cfg: &Config, state: &AppState) -> bool {
    if !cfg.prefs.backup_local {
        return true;
    }
    let dir = backup_dir(cfg);
    let ts = ts_filename();
    let prefix = profiles::backup_prefix(&cfg.active_profile);
    let fname = format!("{prefix}{ts}.json");
    let written = std::fs::create_dir_all(&dir).and_then(|()| {
        let text = serde_json::to_string_pretty(state).map_err(std::io::Error::other)?;
        write_atomic(&dir.join(&fname), &text)
    });
    if let Err(e) = written {
        report!("backup: {e}");
        crate::warn::user(format!("⚠️ {}", t!("save_failed", error = e.to_string())));
        return false;
    }
    // Purge: keep the 30 most recent
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .filter(|e| is_backup_of(&e.file_name().to_string_lossy(), &prefix))
            .map(|e| e.path())
            .collect();
        files.sort();
        if files.len() > 30 {
            for old in &files[..files.len() - 30] {
                let _ = std::fs::remove_file(old);
            }
        }
    }
    true
}

/// True the first time it is called on a given day for a profile. Android closes the app
/// without telling it, so the backup normally made on exit is made at startup instead.
pub fn first_start_of_the_day(cfg: &Config) -> bool {
    let stamp = sibling(&data_path(cfg), ".daily");
    let today = jiff::ZonedDateTime::now().date().to_string();
    if std::fs::read_to_string(&stamp).is_ok_and(|seen| seen == today) {
        return false;
    }
    if let Err(e) = write_atomic(&stamp, &today) {
        report!("backup: {e}");
    }
    true
}

/// Removes the files of a deleted profile. They are kept if the wanted backup fails.
pub fn delete_local_data(cfg: &Config) {
    if let Some(state) = load_local(cfg)
        && !backup_local_fn(cfg, &state)
    {
        return;
    }
    let path = data_path(cfg);
    for suffix in ["", ".bak", ".sync", ".daily", ".backup-failed"] {
        if let Err(e) = std::fs::remove_file(sibling(&path, suffix))
            && e.kind() != std::io::ErrorKind::NotFound
        {
            report!("profile: {e}");
        }
    }
}

// ── Export / Import ───────────────────────────────────────────────────────────

/// Where the "Save as" dialog starts.
#[cfg(not(target_os = "android"))]
pub fn default_export_path() -> PathBuf {
    dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("oxyshop.json")
}

/// Exports to an explicit path chosen by the user through the "Save as"
/// dialog (desktop).
pub fn export_json_to(dest: &Path, state: &AppState) -> Result<PathBuf, String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    std::fs::write(dest, text).map_err(|e| e.to_string())?;
    Ok(dest.to_path_buf())
}

pub fn import_json(path: &str) -> Result<AppState, String> {
    let text = crate::limits::read_file(Path::new(path))?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_rotation_stays_within_one_profile() {
        let main = profiles::backup_prefix(profiles::MAIN);
        let other = profiles::backup_prefix("a-1");
        assert!(is_backup_of("oxyshop_2026-12-14_101500.json", &main));
        assert!(!is_backup_of("oxyshop_p_a-1_2026-12-14_101500.json", &main));
        assert!(is_backup_of("oxyshop_p_a-1_2026-12-14_101500.json", &other));
        assert!(!is_backup_of("oxyshop_2026-12-14_101500.json", &other));
    }

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn scratch_dir(name: &str) -> std::io::Result<PathBuf> {
        let dir = std::env::temp_dir().join(format!("oxyshop_test_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn state_with(key: &str) -> AppState {
        let mut state = AppState::default();
        state.checked.insert(key.to_string(), true);
        state
    }

    #[cfg(not(target_os = "android"))]
    fn local_cfg(dir: &Path) -> Config {
        Config {
            data_dir: dir.to_string_lossy().into_owned(),
            ..Config::default()
        }
    }

    #[test]
    fn atomic_write_replaces_the_file_and_leaves_no_temp() -> TestResult {
        let dir = scratch_dir("atomic")?;
        let path = dir.join("data.json");
        write_atomic(&path, "{\"v\":1}")?;
        write_atomic(&path, "{\"v\":2}")?;
        assert_eq!(std::fs::read_to_string(&path)?, "{\"v\":2}");
        assert!(!sibling(&path, ".tmp").exists());
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn atomic_write_to_a_missing_directory_fails_cleanly() -> TestResult {
        let dir = scratch_dir("atomic_missing")?;
        let path = dir.join("nope").join("data.json");
        assert!(write_atomic(&path, "{}").is_err());
        assert!(!sibling(&path, ".tmp").exists());
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn save_then_load_returns_the_same_state() -> TestResult {
        let dir = scratch_dir("roundtrip")?;
        let cfg = local_cfg(&dir);
        save_local(&cfg, &state_with("fruits:apple"))?;
        let loaded = load_local(&cfg).ok_or("state not loaded")?;
        assert_eq!(loaded.checked.get("fruits:apple"), Some(&true));
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn a_corrupted_profile_falls_back_to_the_previous_save() -> TestResult {
        let dir = scratch_dir("fallback")?;
        let cfg = local_cfg(&dir);
        save_local(&cfg, &state_with("first"))?;
        save_local(&cfg, &state_with("second"))?;
        let path = data_path(&cfg);
        std::fs::write(&path, "{\"stock\": [")?;
        let loaded = load_local(&cfg).ok_or("no fallback")?;
        assert!(loaded.checked.contains_key("first"));
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn a_corrupted_profile_is_kept_aside_and_forgets_the_sync_reference() -> TestResult {
        let dir = scratch_dir("aside")?;
        let cfg = local_cfg(&dir);
        save_local(&cfg, &state_with("first"))?;
        save_local(&cfg, &state_with("second"))?;
        let path = data_path(&cfg);
        std::fs::write(&path, "{\"stock\": [")?;
        std::fs::write(sibling(&path, ".sync"), "{}")?;
        assert!(load_local(&cfg).is_some());
        assert!(!path.exists());
        assert!(!sibling(&path, ".sync").exists());
        let kept = std::fs::read_dir(path.parent().ok_or("no parent")?)?
            .flatten()
            .any(|e| e.file_name().to_string_lossy().contains(".unreadable-"));
        assert!(kept);
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn a_corrupted_profile_never_replaces_the_good_backup() -> TestResult {
        let dir = scratch_dir("keep_bak")?;
        let cfg = local_cfg(&dir);
        save_local(&cfg, &state_with("first"))?;
        save_local(&cfg, &state_with("second"))?;
        let path = data_path(&cfg);
        std::fs::write(&path, "{\"stock\": [")?;
        save_local(&cfg, &state_with("third"))?;
        let bak = std::fs::read_to_string(sibling(&path, ".bak"))?;
        assert!(bak.contains("first"));
        let loaded = load_local(&cfg).ok_or("state not loaded")?;
        assert!(loaded.checked.contains_key("third"));
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn data_is_still_saved_when_local_backup_is_off() -> TestResult {
        let dir = scratch_dir("disabled")?;
        let mut cfg = local_cfg(&dir);
        cfg.prefs.backup_local = false;
        save_local(&cfg, &state_with("x"))?;
        backup_local_fn(&cfg, &state_with("x"));
        let loaded = load_local(&cfg).ok_or("state not loaded")?;
        assert!(loaded.checked.contains_key("x"));
        assert!(!backup_dir(&cfg).exists());
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn a_backup_that_cannot_be_written_is_reported() -> TestResult {
        let dir = scratch_dir("backup_blocked")?;
        let cfg = local_cfg(&dir);
        std::fs::write(backup_dir(&cfg), "not a folder")?;
        assert!(!backup_local_fn(&cfg, &state_with("x")));
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn a_deleted_profile_leaves_no_data_with_local_backup_off() -> TestResult {
        let dir = scratch_dir("delete")?;
        let mut cfg = local_cfg(&dir);
        cfg.prefs.backup_local = false;
        save_local(&cfg, &state_with("first"))?;
        save_local(&cfg, &state_with("second"))?;
        delete_local_data(&cfg);
        assert!(load_local(&cfg).is_none());
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn the_daily_backup_is_due_once_a_day() -> TestResult {
        let dir = scratch_dir("daily")?;
        let cfg = local_cfg(&dir);
        assert!(first_start_of_the_day(&cfg));
        assert!(!first_start_of_the_day(&cfg));
        std::fs::write(sibling(&data_path(&cfg), ".daily"), "2020-01-01")?;
        assert!(first_start_of_the_day(&cfg));
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn local_backups_keep_the_thirty_most_recent_of_the_active_profile() -> TestResult {
        let dir = scratch_dir("rotation")?;
        let cfg = local_cfg(&dir);
        let backups = backup_dir(&cfg);
        std::fs::create_dir_all(&backups)?;
        let prefix = profiles::backup_prefix(&cfg.active_profile);
        for day in 1..=35 {
            std::fs::write(
                backups.join(format!("{prefix}2026-01-{day:02}_000000.json")),
                "{}",
            )?;
        }
        let other = backups.join("oxyshop_p_a-1_2026-01-01_000000.json");
        std::fs::write(&other, "{}")?;
        backup_local_fn(&cfg, &state_with("x"));
        let kept = std::fs::read_dir(&backups)?
            .flatten()
            .filter(|e| is_backup_of(&e.file_name().to_string_lossy(), &prefix))
            .count();
        assert_eq!(kept, 30);
        assert!(
            !backups
                .join(format!("{prefix}2026-01-01_000000.json"))
                .exists()
        );
        assert!(other.exists());
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
