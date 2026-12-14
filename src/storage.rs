use crate::data::AppState;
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

/// Dossier racine des données. Sur desktop : oxyshop_config/ à côté de l'exe
/// sauf si data_dir est renseigné.
fn base_dir(cfg: &DavConfig) -> PathBuf {
    #[cfg(target_os = "android")]
    {
        let _ = cfg;
        if let Some(p) = ANDROID_DATA_DIR.get() {
            return p.clone();
        }
        return PathBuf::from(".");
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
    base_dir(cfg).join("oxyshop.json")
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

fn marker_filename() -> &'static str {
    "oxyshop.sync.json"
}

// ── Local JSON ────────────────────────────────────────────────────────────────

pub fn load_local(cfg: &DavConfig) -> Option<AppState> {
    let path = data_path(cfg);
    let text = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str(&text).ok()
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
    std::fs::write(&path, text)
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

    pub fn file_url(&self) -> String {
        format!("{}oxyshop.json", self.base())
    }

    pub fn marker_url(&self) -> String {
        format!("{}{}", self.base(), marker_filename())
    }

    pub fn backup_url(&self, ts: &str) -> String {
        format!("{}backup/oxyshop_{}.json", self.base(), ts)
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
    std::fs::write(&path, text)
}

pub fn clear_config() -> std::io::Result<()> {
    Vault::system().forget(&account_name("webdav"));
    for i in 0..MAX_EXTRA {
        Vault::system().forget(&extra_account(i));
    }
    // L'absence du fichier n'est pas une erreur : "pas de config" est un état valide.
    match std::fs::remove_file(config_path()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

// ── Validation des URLs ──────────────────────────────────────────────────────
//
// Toute URL WebDAV renseignée par l'utilisateur est validée avant d'être
// utilisée pour construire une requête réseau : on vérifie qu'elle est
// syntaxiquement correcte et qu'elle utilise un schéma http/https. Cela évite
// les requêtes malformées ou les tentatives d'exploitation via une URL
// bricolée (ex: "ht tp://...", "file:///etc/passwd", espaces, etc.).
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
    let fname = format!("oxyshop_{}.json", ts);
    let text = match serde_json::to_string_pretty(state) {
        Ok(t) => t,
        Err(_) => return,
    };
    let _ = std::fs::write(dir.join(&fname), &text);
    // Purge : garde les 30 plus récents
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("oxyshop_"))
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

/// Backup complet à la fermeture (local + WebDAV).
pub fn backup_on_exit(cfg: &DavConfig, state: &AppState) {
    backup_local_fn(cfg, state);
    let accounts = cfg.accounts();
    if cfg.backup_webdav && !accounts.is_empty() {
        let body = match serde_json::to_string_pretty(state) {
            Ok(t) => t,
            Err(_) => return,
        };
        std::thread::spawn(move || {
            let ts = ts_filename();
            if let Ok(client) = make_client() {
                for account in &accounts {
                    backup_dav_upload(
                        &client,
                        &account.backup_url(&ts),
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

// ── Marqueur de sync ──────────────────────────────────────────────────────────

fn now_ts() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn read_marker(client: &reqwest::blocking::Client, url: &str, user: &str, pass: &str) -> u64 {
    let resp = match client.get(url).basic_auth(user, Some(pass)).send() {
        Ok(r) if r.status().is_success() => r,
        _ => return 0,
    };
    resp.text().map_or(0, |text| marker_ts(&text))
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

fn write_marker(client: &reqwest::blocking::Client, url: &str, user: &str, pass: &str, ts: u64) {
    let body = marker_body(ts);
    let _ = client
        .put(url)
        .basic_auth(user, Some(pass))
        .header("Content-Type", "application/json")
        .body(body)
        .send();
}

// ── WebDAV ────────────────────────────────────────────────────────────────────

enum Source {
    Dav {
        file: String,
        marker: String,
        user: String,
        pass: String,
    },
    Dropbox(String),
    Google(String),
}

fn sources(cfg: &DavConfig) -> Vec<Source> {
    let mut sources: Vec<Source> = cfg
        .accounts()
        .into_iter()
        .map(|a| Source::Dav {
            file: a.file_url(),
            marker: a.marker_url(),
            user: a.user,
            pass: a.pass,
        })
        .collect();
    if cfg.has_dropbox() {
        sources.push(Source::Dropbox(cfg.dropbox_token.clone()));
    }
    if cfg.has_google() {
        sources.push(Source::Google(cfg.google_token.clone()));
    }
    sources
}

fn source_ts(client: &reqwest::blocking::Client, source: &Source) -> u64 {
    match source {
        Source::Dav {
            marker, user, pass, ..
        } => read_marker(client, marker, user, pass),
        Source::Dropbox(token) => {
            dropbox::download(&dropbox::Api::default(), client, token, marker_filename())
                .ok()
                .flatten()
                .map_or(0, |text| marker_ts(&text))
        }
        Source::Google(token) => {
            google::download(&google::Api::default(), client, token, marker_filename())
                .ok()
                .flatten()
                .map_or(0, |text| marker_ts(&text))
        }
    }
}

fn source_load(client: &reqwest::blocking::Client, source: &Source) -> Result<AppState, String> {
    match source {
        Source::Dav {
            file, user, pass, ..
        } => {
            let resp = client
                .get(file)
                .basic_auth(user, Some(pass))
                .send()
                .map_err(|e| format!("{} — {}", file, e))?;
            if !resp.status().is_success() {
                return Err(format!("{} — HTTP {}", file, resp.status()));
            }
            resp.json::<AppState>()
                .map_err(|e| format!("{} — {}", file, e))
        }
        Source::Dropbox(token) => {
            dropbox_fetch(client, token)?.ok_or_else(|| t!("no_source").into_owned())
        }
        Source::Google(token) => {
            google_fetch(client, token)?.ok_or_else(|| t!("no_source").into_owned())
        }
    }
}

pub fn dropbox_fetch(
    client: &reqwest::blocking::Client,
    token: &str,
) -> Result<Option<AppState>, String> {
    dropbox::download(&dropbox::Api::default(), client, token, "oxyshop.json")
        .and_then(|text| {
            text.map(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
                .transpose()
        })
        .map_err(|e| format!("Dropbox — {e}"))
}

pub fn google_fetch(
    client: &reqwest::blocking::Client,
    token: &str,
) -> Result<Option<AppState>, String> {
    google::download(&google::Api::default(), client, token, "oxyshop.json")
        .and_then(|text| {
            text.map(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
                .transpose()
        })
        .map_err(|e| format!("Google Drive — {e}"))
}

pub fn sync_load(cfg: &DavConfig) -> Result<AppState, String> {
    let client = make_client()?;

    let mut ordered: Vec<(u64, Source)> = sources(cfg)
        .into_iter()
        .map(|s| (source_ts(&client, &s), s))
        .collect();
    // Most recent first; ties keep the configuration order.
    ordered.sort_by_key(|(ts, _)| std::cmp::Reverse(*ts));

    let mut last_err = t!("no_source").into_owned();
    for (_, source) in &ordered {
        match source_load(&client, source) {
            Ok(state) => return Ok(state),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

pub fn sync_save(cfg: &DavConfig, state: &AppState) -> Result<(), String> {
    let body = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    let client = make_client()?;
    let ts = now_ts();
    let mut last_err = String::new();

    for account in cfg.accounts() {
        match client
            .put(account.file_url())
            .basic_auth(&account.user, Some(&account.pass))
            .header("Content-Type", "application/json")
            .body(body.clone())
            .send()
        {
            Ok(r) if matches!(r.status().as_u16(), 200 | 201 | 204) => {
                write_marker(
                    &client,
                    &account.marker_url(),
                    &account.user,
                    &account.pass,
                    ts,
                );
            }
            Ok(r) => {
                last_err = format!("{} — HTTP {}", account.file_url(), r.status());
            }
            Err(e) => {
                last_err = format!("{} — {}", account.file_url(), e);
            }
        }
    }

    if cfg.has_dropbox() {
        let api = dropbox::Api::default();
        let saved = dropbox::upload(&api, &client, &cfg.dropbox_token, "oxyshop.json", &body)
            .and_then(|()| {
                dropbox::upload(
                    &api,
                    &client,
                    &cfg.dropbox_token,
                    marker_filename(),
                    &marker_body(ts),
                )
            });
        if let Err(e) = saved {
            last_err = format!("Dropbox — {e}");
        }
    }

    if cfg.has_google() {
        let api = google::Api::default();
        let saved = google::upload(&api, &client, &cfg.google_token, "oxyshop.json", &body)
            .and_then(|()| {
                google::upload(
                    &api,
                    &client,
                    &cfg.google_token,
                    marker_filename(),
                    &marker_body(ts),
                )
            });
        if let Err(e) = saved {
            last_err = format!("Google Drive — {e}");
        }
    }

    if last_err.is_empty() {
        Ok(())
    } else {
        Err(last_err)
    }
}

pub fn dav_test(account: &DavAccount) -> Result<(), String> {
    validate_dav_url(&account.url)?;
    let client = make_client()?;
    let resp = client
        .head(account.file_url())
        .basic_auth(&account.user, Some(&account.pass))
        .send()
        .map_err(|e| format!("{} — {}", account.file_url(), e))?;
    let s = resp.status().as_u16();
    if s < 500 {
        Ok(())
    } else {
        Err(format!("{} — HTTP {}", account.file_url(), s))
    }
}

// ── Export / Import ───────────────────────────────────────────────────────────

/// Chemin par défaut si l'utilisateur n'en choisit pas un explicitement
/// (utilisé aussi sur Android, où il n'y a pas de sélecteur de fichier natif).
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

/// Exporte vers le chemin par défaut (comportement historique / Android).
#[cfg(target_os = "android")]
pub fn export_json(_cfg: &DavConfig, state: &AppState) -> Result<PathBuf, String> {
    export_json_to(&default_export_path(), state)
}

/// Exporte vers un chemin explicite, choisi par l'utilisateur via la boîte
/// de dialogue "Enregistrer sous" (desktop).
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
