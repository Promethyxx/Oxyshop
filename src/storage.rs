use crate::data::AppState;
use crate::profiles::{self, Profile};
use crate::secrets::Vault;
use crate::{dropbox, google};
use std::path::{Path, PathBuf};
use url::Url;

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
fn local_dir() -> PathBuf {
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
fn base_dir(cfg: &DavConfig) -> PathBuf {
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

fn backup_dir(cfg: &DavConfig) -> PathBuf {
    base_dir(cfg).join("backup")
}

fn data_path(cfg: &DavConfig) -> PathBuf {
    base_dir(cfg).join(profiles::data_file(&cfg.active_profile))
}

fn config_path() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        local_dir().join("config.json")
    }
    #[cfg(not(target_os = "android"))]
    {
        app_dir().join("config.json")
    }
}

// ── Local JSON ────────────────────────────────────────────────────────────────

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = sibling(path, ".tmp");
    let written = (|| {
        let mut file = std::fs::File::create(&tmp)?;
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

pub fn load_local(cfg: &DavConfig) -> Option<AppState> {
    let path = data_path(cfg);
    read_state(&path).or_else(|| read_state(&sibling(&path, ".bak")))
}

pub fn save_local(cfg: &DavConfig, state: &AppState) -> std::io::Result<()> {
    if !cfg.backup_local {
        return Ok(());
    }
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

// ── Config ────────────────────────────────────────────────────────────────────

pub const MAX_EXTRA: usize = 16;

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct DavAccount {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub pass: String,
}

impl DavAccount {
    pub fn is_complete(&self) -> bool {
        !self.url.is_empty() && !self.user.is_empty() && !self.pass.is_empty()
    }

    fn base(&self) -> String {
        if self.url.ends_with('/') {
            self.url.clone()
        } else {
            format!("{}/", self.url)
        }
    }

    pub fn file_url(&self, name: &str) -> String {
        format!("{}{name}", self.base())
    }

    pub fn backup_url(&self, prefix: &str, ts: &str) -> String {
        format!("{}backup/{prefix}{ts}.json", self.base())
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DavConfig {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub pass: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url2: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user2: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pass2: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub dav2_enabled: bool,
    #[serde(default)]
    pub extra: Vec<DavAccount>,
    #[serde(default)]
    pub data_dir: String,
    #[serde(default = "default_true")]
    pub backup_local: bool,
    #[serde(default = "default_true")]
    pub backup_webdav: bool,
    #[serde(default = "default_true")]
    pub tab_menu: bool,
    #[serde(default = "default_true")]
    pub tab_stock: bool,
    #[serde(default = "default_true")]
    pub tab_courses: bool,
    #[serde(default = "default_true")]
    pub tab_wishlist: bool,
    #[serde(default = "default_true")]
    pub notify_enabled: bool,
    #[serde(default = "default_notify_days")]
    pub notify_days: i32,
    #[serde(default = "default_notify_hour")]
    pub notify_hour: i32,
    #[serde(default)]
    pub auto_remove_expired: bool,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub dropbox_token: String,
    #[serde(default)]
    pub google_token: String,
    #[serde(default)]
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub active_profile: String,
}

impl Default for DavConfig {
    fn default() -> Self {
        Self {
            url: String::new(),
            user: String::new(),
            pass: String::new(),
            url2: String::new(),
            user2: String::new(),
            pass2: String::new(),
            dav2_enabled: false,
            extra: Vec::new(),
            data_dir: String::new(),
            backup_local: true,
            backup_webdav: true,
            tab_menu: true,
            tab_stock: true,
            tab_courses: true,
            tab_wishlist: true,
            notify_enabled: true,
            notify_days: default_notify_days(),
            notify_hour: default_notify_hour(),
            auto_remove_expired: false,
            language: String::new(),
            dropbox_token: String::new(),
            google_token: String::new(),
            profiles: vec![Profile::default()],
            active_profile: String::new(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_notify_days() -> i32 {
    7
}

fn default_notify_hour() -> i32 {
    9
}

impl DavConfig {
    pub fn is_complete(&self) -> bool {
        !self.url.is_empty() && !self.user.is_empty() && !self.pass.is_empty()
    }

    pub fn primary(&self) -> DavAccount {
        DavAccount {
            url: self.url.clone(),
            user: self.user.clone(),
            pass: self.pass.clone(),
        }
    }

    /// Every WebDAV account that is filled in and has a valid address.
    pub fn accounts(&self) -> Vec<DavAccount> {
        std::iter::once(self.primary())
            .chain(self.extra.iter().cloned())
            .filter(|a| a.is_complete() && validate_dav_url(&a.url).is_ok())
            .collect()
    }

    pub fn has_dropbox(&self) -> bool {
        !self.dropbox_token.is_empty()
    }

    pub fn has_google(&self) -> bool {
        !self.google_token.is_empty()
    }

    pub fn has_webdav(&self) -> bool {
        self.is_complete() || self.extra.iter().any(DavAccount::is_complete)
    }

    pub fn sync_configured(&self) -> bool {
        self.has_webdav() || self.has_dropbox() || self.has_google()
    }

    pub fn live_profiles(&self) -> impl Iterator<Item = &Profile> {
        self.profiles.iter().filter(|p| !p.deleted)
    }

    pub fn normalize_profiles(&mut self) {
        profiles::normalize(&mut self.profiles);
        if self.live_profiles().all(|p| p.slug != self.active_profile) {
            let first = self.live_profiles().next().map(|p| p.slug.clone());
            self.active_profile = first.unwrap_or_default();
        }
    }

    pub fn for_profile(&self, slug: &str) -> Self {
        Self {
            active_profile: slug.to_string(),
            ..self.clone()
        }
    }

    pub fn data_dir_display(&self) -> String {
        if self.data_dir.trim().is_empty() {
            base_dir(self).to_string_lossy().to_string()
        } else {
            self.data_dir.clone()
        }
    }

    pub fn backup_dir_display(&self) -> String {
        backup_dir(self).to_string_lossy().to_string()
    }
}

fn account_name(name: &str) -> String {
    format!("{name}@{}", config_path().display())
}

fn extra_account(index: usize) -> String {
    account_name(&format!("webdav{}", index + 2))
}

pub fn load_config() -> DavConfig {
    let path = config_path();
    let mut cfg: DavConfig = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let vault = Vault::system();
    let mut clear_text = vault.open(&account_name("webdav"), &mut cfg.pass);
    clear_text |= vault.open(&account_name("dropbox"), &mut cfg.dropbox_token);
    clear_text |= vault.open(&account_name("google"), &mut cfg.google_token);

    if !cfg.url2.is_empty() {
        vault.open(&extra_account(0), &mut cfg.pass2);
        if cfg.dav2_enabled && !cfg.user2.is_empty() && !cfg.pass2.is_empty() {
            cfg.extra.insert(
                0,
                DavAccount {
                    url: std::mem::take(&mut cfg.url2),
                    user: std::mem::take(&mut cfg.user2),
                    pass: std::mem::take(&mut cfg.pass2),
                },
            );
        }
        cfg.url2.clear();
        cfg.user2.clear();
        cfg.pass2.clear();
        cfg.dav2_enabled = false;
        clear_text = true;
    }
    cfg.extra.truncate(MAX_EXTRA);
    for (i, account) in cfg.extra.iter_mut().enumerate() {
        clear_text |= vault.open(&extra_account(i), &mut account.pass);
    }
    cfg.normalize_profiles();
    if clear_text && let Err(e) = save_config(&cfg) {
        eprintln!("config: {e}");
    }
    cfg
}

pub fn save_config(cfg: &DavConfig) -> std::io::Result<()> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut stored = cfg.clone();
    let vault = Vault::system();
    vault.seal(&account_name("webdav"), &mut stored.pass);
    vault.seal(&account_name("dropbox"), &mut stored.dropbox_token);
    vault.seal(&account_name("google"), &mut stored.google_token);
    for (i, account) in stored.extra.iter_mut().enumerate() {
        vault.seal(&extra_account(i), &mut account.pass);
    }
    for i in stored.extra.len()..MAX_EXTRA {
        vault.seal(&extra_account(i), &mut String::new());
    }
    let text = serde_json::to_string_pretty(&stored).map_err(std::io::Error::other)?;
    write_atomic(&path, &text)
}

pub fn clear_config() -> std::io::Result<()> {
    Vault::system().forget(&account_name("webdav"));
    for i in 0..MAX_EXTRA {
        Vault::system().forget(&extra_account(i));
    }
    // A missing file is not an error: "no config" is a valid state.
    match std::fs::remove_file(config_path()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

// ── URL validation ───────────────────────────────────────────────────────────
//
// Every WebDAV URL entered by the user is validated before it is used to
// build a network request: we check that it is syntactically correct and
// uses an http/https scheme. This prevents malformed requests or exploitation
// attempts through a crafted URL (e.g. "ht tp://...", "file:///etc/passwd",
// spaces, etc.).
pub fn validate_dav_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(t!("url_empty").into_owned());
    }
    let url = Url::parse(trimmed).map_err(|e| format!("URL invalide : {}", e))?;
    match url.scheme() {
        "http" | "https" => Ok(url),
        other => Err(t!("bad_scheme", scheme = other).into_owned()),
    }
}

// ── Backup ────────────────────────────────────────────────────────────────────

fn ts_filename() -> String {
    jiff::ZonedDateTime::now()
        .strftime("%Y-%m-%d_%H%M%S")
        .to_string()
}

const BACKUP_SUFFIX_LEN: usize = "2026-01-01_000000.json".len();

fn is_backup_of(file: &str, prefix: &str) -> bool {
    file.strip_prefix(prefix).is_some_and(|rest| {
        rest.len() == BACKUP_SUFFIX_LEN && rest.starts_with(|c: char| c.is_ascii_digit())
    })
}

/// Backup local avec rotation 30 fichiers max.
pub fn backup_local_fn(cfg: &DavConfig, state: &AppState) {
    if !cfg.backup_local {
        return;
    }
    let dir = backup_dir(cfg);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let ts = ts_filename();
    let prefix = profiles::backup_prefix(&cfg.active_profile);
    let fname = format!("{prefix}{ts}.json");
    let text = match serde_json::to_string_pretty(state) {
        Ok(t) => t,
        Err(_) => return,
    };
    let _ = write_atomic(&dir.join(&fname), &text);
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
}

pub fn delete_local_data(cfg: &DavConfig) {
    if let Some(state) = load_local(cfg) {
        backup_local_fn(cfg, &state);
        if cfg.backup_local
            && let Err(e) = std::fs::remove_file(data_path(cfg))
        {
            eprintln!("profile: {e}");
        }
    }
}

fn backup_dav_upload(
    client: &reqwest::blocking::Client,
    url: &str,
    user: &str,
    pass: &str,
    body: &str,
) {
    let _ = client
        .put(url)
        .basic_auth(user, Some(pass))
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send();
}

/// Full backup on exit (local + WebDAV).
pub fn backup_on_exit(cfg: &DavConfig, state: &AppState) {
    backup_local_fn(cfg, state);
    let accounts = cfg.accounts();
    if cfg.backup_webdav && !accounts.is_empty() {
        let body = match serde_json::to_string_pretty(state) {
            Ok(t) => t,
            Err(_) => return,
        };
        let prefix = profiles::backup_prefix(&cfg.active_profile);
        std::thread::spawn(move || {
            let ts = ts_filename();
            if let Ok(client) = make_client() {
                for account in &accounts {
                    backup_dav_upload(
                        &client,
                        &account.backup_url(&prefix, &ts),
                        &account.user,
                        &account.pass,
                        &body,
                    );
                }
            }
        });
    }
}

// ── HTTP client ───────────────────────────────────────────────────────────────

pub fn make_client() -> Result<reqwest::blocking::Client, String> {
    let builder = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(10));

    #[cfg(target_os = "android")]
    let builder = {
        let root_store = rustls::RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        let tls = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
            rustls::crypto::aws_lc_rs::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("tls: {}", e))?
        .with_root_certificates(root_store)
        .with_no_client_auth();
        builder.use_preconfigured_tls(tls)
    };

    builder.build().map_err(|e| format!("client: {}", e))
}

// ── Sync marker ──────────────────────────────────────────────────────────────

fn now_ts() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn marker_ts(text: &str) -> u64 {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| v["ts"].as_u64())
        .unwrap_or(0)
}

fn marker_body(ts: u64) -> String {
    format!("{{\"ts\":{},\"app\":\"Oxyshop\"}}", ts)
}

// ── Remote files ─────────────────────────────────────────────────────────────

enum Source {
    Dav(DavAccount),
    Dropbox(String),
    Google(String),
}

impl Source {
    /// `Ok(None)` when the file does not exist yet.
    fn read(
        &self,
        client: &reqwest::blocking::Client,
        name: &str,
    ) -> Result<Option<String>, String> {
        match self {
            Source::Dav(account) => {
                let url = account.file_url(name);
                let resp = client
                    .get(&url)
                    .basic_auth(&account.user, Some(&account.pass))
                    .send()
                    .map_err(|e| format!("{url} — {e}"))?;
                if resp.status() == reqwest::StatusCode::NOT_FOUND {
                    return Ok(None);
                }
                if !resp.status().is_success() {
                    return Err(format!("{url} — HTTP {}", resp.status()));
                }
                resp.text().map(Some).map_err(|e| format!("{url} — {e}"))
            }
            Source::Dropbox(token) => {
                dropbox::download(&dropbox::Api::default(), client, token, name)
                    .map_err(|e| format!("Dropbox — {e}"))
            }
            Source::Google(token) => google::download(&google::Api::default(), client, token, name)
                .map_err(|e| format!("Google Drive — {e}")),
        }
    }

    fn write(
        &self,
        client: &reqwest::blocking::Client,
        name: &str,
        body: &str,
    ) -> Result<(), String> {
        match self {
            Source::Dav(account) => {
                let url = account.file_url(name);
                let resp = client
                    .put(&url)
                    .basic_auth(&account.user, Some(&account.pass))
                    .header("Content-Type", "application/json")
                    .body(body.to_string())
                    .send()
                    .map_err(|e| format!("{url} — {e}"))?;
                if matches!(resp.status().as_u16(), 200 | 201 | 204) {
                    Ok(())
                } else {
                    Err(format!("{url} — HTTP {}", resp.status()))
                }
            }
            Source::Dropbox(token) => {
                dropbox::upload(&dropbox::Api::default(), client, token, name, body)
                    .map_err(|e| format!("Dropbox — {e}"))
            }
            Source::Google(token) => {
                google::upload(&google::Api::default(), client, token, name, body)
                    .map_err(|e| format!("Google Drive — {e}"))
            }
        }
    }
}

fn sources(cfg: &DavConfig) -> Vec<Source> {
    let mut sources: Vec<Source> = cfg.accounts().into_iter().map(Source::Dav).collect();
    if cfg.has_dropbox() {
        sources.push(Source::Dropbox(cfg.dropbox_token.clone()));
    }
    if cfg.has_google() {
        sources.push(Source::Google(cfg.google_token.clone()));
    }
    sources
}

pub fn dropbox_fetch(
    client: &reqwest::blocking::Client,
    token: &str,
    name: &str,
) -> Result<Option<AppState>, String> {
    dropbox::download(&dropbox::Api::default(), client, token, name)
        .and_then(|text| {
            text.map(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
                .transpose()
        })
        .map_err(|e| format!("Dropbox — {e}"))
}

pub fn google_fetch(
    client: &reqwest::blocking::Client,
    token: &str,
    name: &str,
) -> Result<Option<AppState>, String> {
    google::download(&google::Api::default(), client, token, name)
        .and_then(|text| {
            text.map(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
                .transpose()
        })
        .map_err(|e| format!("Google Drive — {e}"))
}

pub fn sync_load(cfg: &DavConfig) -> Result<AppState, String> {
    let client = make_client()?;
    let marker = profiles::marker_file(&cfg.active_profile);
    let data = profiles::data_file(&cfg.active_profile);

    let mut ordered: Vec<(u64, Source)> = sources(cfg)
        .into_iter()
        .map(|s| {
            let ts = s
                .read(&client, &marker)
                .ok()
                .flatten()
                .map_or(0, |text| marker_ts(&text));
            (ts, s)
        })
        .collect();
    // Most recent first; ties keep the configuration order.
    ordered.sort_by_key(|(ts, _)| std::cmp::Reverse(*ts));

    let mut last_err = t!("no_source").into_owned();
    for (_, source) in &ordered {
        match source.read(&client, &data) {
            Ok(Some(text)) => match serde_json::from_str(&text) {
                Ok(state) => return Ok(state),
                Err(e) => last_err = e.to_string(),
            },
            Ok(None) => {}
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

pub fn sync_save(cfg: &DavConfig, state: &AppState) -> Result<(), String> {
    let body = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    let client = make_client()?;
    let marker = marker_body(now_ts());
    let marker_name = profiles::marker_file(&cfg.active_profile);
    let data_name = profiles::data_file(&cfg.active_profile);
    let mut last_err = String::new();

    for source in sources(cfg) {
        let saved = source
            .write(&client, &data_name, &body)
            .and_then(|()| source.write(&client, &marker_name, &marker));
        if let Err(e) = saved {
            last_err = e;
        }
    }

    if last_err.is_empty() {
        Ok(())
    } else {
        Err(last_err)
    }
}

/// Sends the local data of a profile the source has never seen.
fn upload_missing(client: &reqwest::blocking::Client, source: &Source, cfg: &DavConfig) {
    let name = profiles::data_file(&cfg.active_profile);
    let Some(body) = load_local(cfg).and_then(|s| serde_json::to_string_pretty(&s).ok()) else {
        return;
    };
    if !matches!(source.read(client, &name), Ok(None)) {
        return;
    }
    let saved = source.write(client, &name, &body).and_then(|()| {
        source.write(
            client,
            &profiles::marker_file(&cfg.active_profile),
            &marker_body(now_ts()),
        )
    });
    if let Err(e) = saved {
        eprintln!("profiles: {e}");
    }
}

/// Merges the profile list of every reachable source and writes it back where it differs.
pub fn sync_profiles(cfg: &DavConfig, main_is_empty: bool) -> Result<Vec<Profile>, String> {
    let client = make_client()?;
    let mut reached = Vec::new();
    let mut remote = Vec::new();
    let mut last_err = None;
    for source in sources(cfg) {
        match source.read(&client, profiles::INDEX_FILE) {
            Ok(text) => {
                let list = match text {
                    Some(t) => match profiles::parse_index(&t) {
                        Some(list) => Some(list),
                        None => {
                            last_err = Some(format!("{}: invalid", profiles::INDEX_FILE));
                            continue;
                        }
                    },
                    None => None,
                };
                if let Some(list) = &list {
                    remote = profiles::merge(&remote, list);
                }
                reached.push((source, list));
            }
            Err(e) => last_err = Some(e),
        }
    }
    if reached.is_empty()
        && let Some(e) = last_err
    {
        return Err(e);
    }

    let merged = profiles::reconcile(&cfg.profiles, &remote, main_is_empty);
    for (source, list) in &reached {
        let unlisted = merged.iter().filter(|p| {
            !p.deleted
                && list
                    .as_ref()
                    .is_none_or(|l| l.iter().all(|r| r.slug != p.slug))
        });
        for profile in unlisted {
            upload_missing(&client, source, &cfg.for_profile(&profile.slug));
        }
    }
    let single_untouched = matches!(merged.as_slice(), [p] if profiles::is_untouched_main(p));
    if !single_untouched {
        let body = profiles::index_json(&merged);
        for (source, list) in reached {
            if list.is_none_or(|l| !profiles::same(&l, &merged))
                && let Err(e) = source.write(&client, profiles::INDEX_FILE, &body)
            {
                eprintln!("profiles: {e}");
            }
        }
    }
    Ok(merged)
}

pub fn dav_test(account: &DavAccount) -> Result<(), String> {
    validate_dav_url(&account.url)?;
    let client = make_client()?;
    let resp = client
        .head(account.file_url(&profiles::data_file(profiles::MAIN)))
        .basic_auth(&account.user, Some(&account.pass))
        .send()
        .map_err(|e| format!("{} — {}", account.url, e))?;
    let s = resp.status().as_u16();
    if s < 500 {
        Ok(())
    } else {
        Err(format!("{} — HTTP {}", account.url, s))
    }
}

// ── Export / Import ───────────────────────────────────────────────────────────

/// Default path when the user does not pick one explicitly
/// (also used on Android, which has no native file picker).
pub fn default_export_path() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        local_dir().join("oxyshop.json")
    }
    #[cfg(not(target_os = "android"))]
    {
        dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("oxyshop.json")
    }
}

/// Exports to the default path (legacy behavior / Android).
#[cfg(target_os = "android")]
pub fn export_json(_cfg: &DavConfig, state: &AppState) -> Result<PathBuf, String> {
    export_json_to(&default_export_path(), state)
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
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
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

    #[test]
    fn a_config_without_profiles_gets_the_main_one() {
        let mut cfg: DavConfig = serde_json::from_str("{}").unwrap_or_default();
        cfg.active_profile = "gone".into();
        cfg.normalize_profiles();
        assert_eq!(cfg.live_profiles().count(), 1);
        assert_eq!(cfg.active_profile, profiles::MAIN);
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
    fn local_cfg(dir: &Path) -> DavConfig {
        DavConfig {
            data_dir: dir.to_string_lossy().into_owned(),
            ..DavConfig::default()
        }
    }

    #[test]
    fn sync_marker_round_trips_and_rejects_garbage() {
        assert_eq!(marker_ts(&marker_body(1_700_000_000)), 1_700_000_000);
        assert_eq!(marker_ts("not json"), 0);
        assert_eq!(marker_ts("{}"), 0);
        assert_eq!(marker_ts("{\"ts\":\"soon\"}"), 0);
    }

    #[test]
    fn dav_urls_are_built_with_or_without_trailing_slash() {
        let with = DavAccount {
            url: "https://cloud.example/dav/".into(),
            ..DavAccount::default()
        };
        let without = DavAccount {
            url: "https://cloud.example/dav".into(),
            ..DavAccount::default()
        };
        assert_eq!(
            with.file_url("oxyshop.json"),
            "https://cloud.example/dav/oxyshop.json"
        );
        assert_eq!(with.file_url("a.json"), without.file_url("a.json"));
        assert_eq!(
            without.backup_url("oxyshop_", "2026-12-15_101500"),
            "https://cloud.example/dav/backup/oxyshop_2026-12-15_101500.json"
        );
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
    fn nothing_is_written_when_local_backup_is_off() -> TestResult {
        let dir = scratch_dir("disabled")?;
        let mut cfg = local_cfg(&dir);
        cfg.backup_local = false;
        save_local(&cfg, &state_with("x"))?;
        assert!(!data_path(&cfg).exists());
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
        assert!(!backups.join(format!("{prefix}2026-01-01_000000.json")).exists());
        assert!(other.exists());
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
