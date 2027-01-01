use super::local::{sibling, ts_filename, write_private};
use super::paths::{backup_dir, base_dir, config_path, old_config_path};
use crate::domain::profiles::{self, Profile};
use crate::secrets::Vault;
use crate::sync::cloud::Cloud;
use std::path::Path;
use url::Url;

// ── Config ────────────────────────────────────────────────────────────────────

pub const MAX_EXTRA: usize = 16;
const APP_FOLDER: &str = "oxyshop";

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

    /// `oxyshop` inside the address, which is not repeated when it ends with it.
    pub fn folder_url(&self) -> String {
        let url = self.url.trim_end_matches('/');
        let parent = match url.rsplit_once('/') {
            Some((parent, last))
                if last.eq_ignore_ascii_case(APP_FOLDER)
                    && !parent.ends_with('/')
                    && !parent.ends_with("/dav/files") =>
            {
                parent
            }
            _ => url,
        };
        format!("{parent}/{APP_FOLDER}/")
    }

    pub fn file_url(&self, name: &str) -> String {
        format!("{}{name}", self.folder_url())
    }

    pub fn backup_url(&self, prefix: &str, ts: &str) -> String {
        format!("{}backup/{prefix}{ts}.json", self.folder_url())
    }
}

/// The servers and clouds the data is exchanged with.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Servers {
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
    pub dropbox_token: String,
    #[serde(default)]
    pub google_token: String,
    #[serde(default)]
    pub onedrive_token: String,
}

/// What the user chose on this device.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Prefs {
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
    pub date_year_first: bool,
    #[serde(default)]
    pub language: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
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
            date_year_first: false,
            language: String::new(),
        }
    }
}

/// `config.json`. The groups are flattened: the file keeps the layout it always had.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Config {
    #[serde(flatten)]
    pub servers: Servers,
    #[serde(flatten)]
    pub prefs: Prefs,
    #[serde(default)]
    pub data_dir: String,
    #[serde(default)]
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub active_profile: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            servers: Servers::default(),
            prefs: Prefs::default(),
            data_dir: String::new(),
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

impl Config {
    pub fn is_complete(&self) -> bool {
        !self.servers.url.is_empty()
            && !self.servers.user.is_empty()
            && !self.servers.pass.is_empty()
    }

    pub fn primary(&self) -> DavAccount {
        DavAccount {
            url: self.servers.url.clone(),
            user: self.servers.user.clone(),
            pass: self.servers.pass.clone(),
        }
    }

    /// Every WebDAV account that is filled in and has a valid address.
    pub fn accounts(&self) -> Vec<DavAccount> {
        std::iter::once(self.primary())
            .chain(self.servers.extra.iter().cloned())
            .filter(|a| a.is_complete() && validate_dav_url(&a.url).is_ok())
            .collect()
    }

    pub fn has_plain_http(&self) -> bool {
        std::iter::once(self.primary())
            .chain(self.servers.extra.iter().cloned())
            .any(|a| Url::parse(a.url.trim()).is_ok_and(|url| plain_http(&url)))
    }

    pub fn connected(&self, cloud: Cloud) -> bool {
        !cloud.token(self).is_empty()
    }

    pub fn has_cloud(&self) -> bool {
        Cloud::ALL.into_iter().any(|cloud| self.connected(cloud))
    }

    pub fn has_webdav(&self) -> bool {
        self.is_complete() || self.servers.extra.iter().any(DavAccount::is_complete)
    }

    pub fn sync_configured(&self) -> bool {
        self.has_webdav() || self.has_cloud()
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
    account_at(name, &config_path())
}

fn account_at(name: &str, config: &Path) -> String {
    format!("{name}@{}", config.display())
}

/// Like `Vault::open`, also looking under the entry of the configuration file an
/// earlier version used. Such an entry is added to `moved`, to be saved again.
fn open_secret(
    vault: &Vault,
    name: &str,
    old: Option<&Path>,
    secret: &mut String,
    moved: &mut Vec<String>,
) -> bool {
    if vault.open(&account_name(name), secret) {
        return true;
    }
    let Some(old) = old.filter(|_| secret.is_empty()) else {
        return false;
    };
    let account = account_at(name, old);
    vault.open(&account, secret);
    let found = !secret.is_empty();
    if found {
        moved.push(account);
    }
    found
}

fn extra_name(index: usize) -> String {
    format!("webdav{}", index + 2)
}

fn extra_account(index: usize) -> String {
    account_name(&extra_name(index))
}

/// A configuration that cannot be read would be replaced by the defaults at the next
/// save: it is renamed first, and the new name returned to tell the user.
pub fn set_aside_unreadable_config() -> Option<String> {
    set_aside(&config_path())
}

fn set_aside(path: &Path) -> Option<String> {
    let readable =
        std::fs::read_to_string(path).map(|text| serde_json::from_str::<Config>(&text).is_ok());
    match readable {
        Ok(true) => return None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Ok(false) | Err(_) => {}
    }
    let kept = sibling(path, &format!(".unreadable-{}", ts_filename()));
    if let Err(e) = std::fs::rename(path, &kept) {
        report!("config: {e}");
        return None;
    }
    kept.file_name().map(|n| n.to_string_lossy().into_owned())
}

pub fn load_config() -> Config {
    let path = config_path();
    let mut cfg: Config = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let vault = Vault::system();
    let old = old_config_path();
    let old = old.as_deref();
    let mut moved = Vec::new();
    let mut clear_text = open_secret(vault, "webdav", old, &mut cfg.servers.pass, &mut moved);
    for cloud in Cloud::ALL {
        let token = cloud.token_mut(&mut cfg);
        clear_text |= open_secret(vault, cloud.key(), old, token, &mut moved);
    }

    if !cfg.servers.url2.is_empty() {
        open_secret(
            vault,
            &extra_name(0),
            old,
            &mut cfg.servers.pass2,
            &mut moved,
        );
        if cfg.servers.dav2_enabled
            && !cfg.servers.user2.is_empty()
            && !cfg.servers.pass2.is_empty()
        {
            cfg.servers.extra.insert(
                0,
                DavAccount {
                    url: std::mem::take(&mut cfg.servers.url2),
                    user: std::mem::take(&mut cfg.servers.user2),
                    pass: std::mem::take(&mut cfg.servers.pass2),
                },
            );
        }
        cfg.servers.url2.clear();
        cfg.servers.user2.clear();
        cfg.servers.pass2.clear();
        cfg.servers.dav2_enabled = false;
        clear_text = true;
    }
    cfg.servers.extra.truncate(MAX_EXTRA);
    for (i, account) in cfg.servers.extra.iter_mut().enumerate() {
        clear_text |= open_secret(vault, &extra_name(i), old, &mut account.pass, &mut moved);
    }
    cfg.normalize_profiles();
    if clear_text {
        match save_config(&cfg) {
            Ok(()) if !vault.insecure() => moved.iter().for_each(|a| vault.forget(a)),
            Ok(()) => {}
            Err(e) => report!("config: {e}"),
        }
    }
    cfg
}

pub fn save_config(cfg: &Config) -> std::io::Result<()> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut stored = cfg.clone();
    let vault = Vault::system();
    vault.seal(&account_name("webdav"), &mut stored.servers.pass);
    for cloud in Cloud::ALL {
        let token = cloud.token_mut(&mut stored);
        // A service may replace its token as it is used: the latest one is the one to keep
        *token = crate::sync::oauth::latest(token);
        vault.seal(&account_name(cloud.key()), token);
    }
    for (i, account) in stored.servers.extra.iter_mut().enumerate() {
        vault.seal(&extra_account(i), &mut account.pass);
    }
    for i in stored.servers.extra.len()..MAX_EXTRA {
        vault.seal(&extra_account(i), &mut String::new());
    }
    let text = serde_json::to_string_pretty(&stored).map_err(std::io::Error::other)?;
    write_private(&path, &text)
}

/// Keeps a refresh token a service has just replaced, without waiting for the next save.
pub fn store_token(name: &str, token: &str) {
    Vault::system().seal(&account_name(name), &mut token.to_string());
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
    let url =
        Url::parse(trimmed).map_err(|e| t!("invalid_url", error = e.to_string()).into_owned())?;
    // These would end up in the log and the sync reference, and break the file addresses
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(t!("invalid_url", error = "user:password@ ? #").into_owned());
    }
    match url.scheme() {
        "http" | "https" if plain_http(&url) => Err(t!("plain_http").into_owned()),
        "http" | "https" => Ok(url),
        other => Err(t!("bad_scheme", scheme = other).into_owned()),
    }
}

/// Plain HTTP would send the password unencrypted. Only the local machine is allowed.
pub fn plain_http(url: &Url) -> bool {
    url.scheme() == "http"
        && !match url.host() {
            Some(url::Host::Domain(domain)) => domain == "localhost",
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_without_profiles_gets_the_main_one() {
        let mut cfg: Config = serde_json::from_str("{}").unwrap_or_default();
        cfg.active_profile = "gone".into();
        cfg.normalize_profiles();
        assert_eq!(cfg.live_profiles().count(), 1);
        assert_eq!(cfg.active_profile, profiles::MAIN);
    }

    #[test]
    fn an_unreadable_config_is_kept_aside() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("oxyshop-aside-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("config.json");
        assert!(set_aside(&path).is_none());
        std::fs::write(&path, "{}")?;
        assert!(set_aside(&path).is_none());
        std::fs::write(&path, "{ broken")?;
        let kept = set_aside(&path).unwrap_or_default();
        assert!(!path.exists());
        assert_eq!(std::fs::read_to_string(dir.join(kept))?, "{ broken");
        std::fs::remove_dir_all(&dir)
    }

    #[test]
    fn plain_http_is_only_accepted_on_the_local_machine() {
        for url in ["http://cloud.example.com/dav", "HTTP://192.168.1.20/dav"] {
            assert!(validate_dav_url(url).is_err(), "{url}");
        }
        for url in [
            "https://cloud.example.com/dav",
            "http://localhost:8080/dav",
            "http://127.0.0.1/dav",
            "http://[::1]/dav",
        ] {
            assert!(validate_dav_url(url).is_ok(), "{url}");
        }
    }

    #[test]
    fn credentials_query_and_fragment_are_refused() {
        for url in [
            "https://me@cloud.example.com/dav",
            "https://me:secret@cloud.example.com/dav",
            "https://cloud.example.com/dav?token=1",
            "https://cloud.example.com/dav#part",
        ] {
            assert!(validate_dav_url(url).is_err(), "{url}");
        }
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
            "https://cloud.example/dav/oxyshop/oxyshop.json"
        );
        assert_eq!(with.file_url("a.json"), without.file_url("a.json"));
        assert_eq!(
            without.backup_url("oxyshop_", "2026-12-15_101500"),
            "https://cloud.example/dav/oxyshop/backup/oxyshop_2026-12-15_101500.json"
        );
        let folder = |url: &str| {
            DavAccount {
                url: url.into(),
                ..DavAccount::default()
            }
            .folder_url()
        };
        assert_eq!(
            folder("https://x.org/Oxyon/Oxyshop/"),
            "https://x.org/Oxyon/oxyshop/"
        );
        assert_eq!(folder("https://oxyshop"), "https://oxyshop/oxyshop/");
    }

    #[test]
    fn the_file_keeps_its_flat_layout() -> Result<(), serde_json::Error> {
        let old = r#"{"url":"https://x.org","user":"u","pass":"p","data_dir":"d",
            "tab_menu":false,"notify_days":3,"language":"fr","dropbox_token":"t",
            "active_profile":"main"}"#;
        let cfg: Config = serde_json::from_str(old)?;
        assert_eq!(cfg.servers.url, "https://x.org");
        assert_eq!(cfg.servers.dropbox_token, "t");
        assert!(!cfg.prefs.tab_menu && cfg.prefs.tab_stock);
        assert_eq!((cfg.prefs.notify_days, cfg.prefs.notify_hour), (3, 9));
        let saved = serde_json::to_value(&cfg)?;
        for (key, value) in serde_json::from_str::<serde_json::Map<_, _>>(old)? {
            assert_eq!(saved[&key], value, "{key}");
        }
        Ok(())
    }
}
