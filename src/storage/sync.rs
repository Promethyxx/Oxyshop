use super::config::{Config, DavAccount, validate_dav_url};
use super::local::{
    backup_local_fn, is_backup_of, load_local, save_local, sibling, ts_filename, write_atomic,
};
use super::paths::data_path;
use crate::domain::data::AppState;
use crate::domain::merge;
use crate::domain::profiles::{self, Profile};
use crate::error::Error;
use crate::sync::cloud::Cloud;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// Create the `oxyshop` folder and its backup folder when missing, once per run.
pub fn prepare_folder(
    client: &reqwest::blocking::Client,
    account: &DavAccount,
) -> Result<(), Error> {
    static READY: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let folder = account.folder_url();
    let key = format!("{}@{folder}", account.user);
    if READY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(&key)
    {
        return Ok(());
    }
    let mkcol = reqwest::Method::from_bytes(b"MKCOL").map_err(|e| Error::Other(e.to_string()))?;
    for url in [folder.clone(), format!("{folder}backup/")] {
        let status = client
            .request(mkcol.clone(), &url)
            .basic_auth(&account.user, Some(&account.pass))
            .send()
            .map_err(|e| Error::from(e).at(url.clone()))?
            .status();
        // 405: the folder is already there
        if !status.is_success() && status != reqwest::StatusCode::METHOD_NOT_ALLOWED {
            return Err(Error::status(status).at(url.clone()));
        }
    }
    READY.lock().unwrap_or_else(|e| e.into_inner()).push(key);
    Ok(())
}

const SERVER_BACKUPS_KEPT: usize = 30;
/// Deletions per run, so that a long backlog does not hold the window open.
const SERVER_BACKUPS_PURGED: usize = 50;

fn backup_dav_upload(
    client: &reqwest::blocking::Client,
    account: &DavAccount,
    (prefix, ts): (&str, &str),
    body: &str,
) -> Result<(), Error> {
    prepare_folder(client, account)?;
    let url = account.backup_url(prefix, ts);
    let status = client
        .put(&url)
        .basic_auth(&account.user, Some(&account.pass))
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()
        .map_err(|e| Error::from(e).at(url.clone()))?
        .status();
    if status.is_success() {
        Ok(())
    } else {
        Err(Error::status(status).at(url.clone()))
    }
}

/// The names in a WebDAV listing that are backups of the profile.
fn backup_names(listing: &str, prefix: &str) -> Vec<String> {
    let mut names: Vec<String> = listing
        .split('<')
        .filter_map(|part| part.split_once('>'))
        .filter(|(tag, _)| tag.rsplit(':').next() == Some("href"))
        .filter_map(|(_, href)| href.trim().rsplit('/').next())
        .filter(|name| is_backup_of(name, prefix))
        .map(str::to_string)
        .collect();
    names.sort();
    names
}

fn purge_dav_backups(
    client: &reqwest::blocking::Client,
    account: &DavAccount,
    prefix: &str,
) -> Result<(), Error> {
    let folder = format!("{}backup/", account.folder_url());
    let propfind =
        reqwest::Method::from_bytes(b"PROPFIND").map_err(|e| Error::Other(e.to_string()))?;
    let response = client
        .request(propfind, &folder)
        .basic_auth(&account.user, Some(&account.pass))
        .header("Depth", "1")
        .send()
        .map_err(|e| Error::from(e).at(folder.clone()))?;
    if !response.status().is_success() {
        return Err(Error::status(response.status()).at(folder.clone()));
    }
    let names = backup_names(&crate::limits::read_text(response)?, prefix);
    let excess = names.len().saturating_sub(SERVER_BACKUPS_KEPT);
    for name in names.iter().take(excess.min(SERVER_BACKUPS_PURGED)) {
        client
            .delete(format!("{folder}{name}"))
            .basic_auth(&account.user, Some(&account.pass))
            .send()
            .map_err(|e| format!("{folder}{name} — {e}"))?;
    }
    Ok(())
}

/// Full backup on exit (local + WebDAV), returns once it is sent.
/// A failure is noted, to be told at the next start.
pub fn backup_on_exit(cfg: &Config, state: &AppState) {
    backup_local_fn(cfg, state);
    let accounts = cfg.accounts();
    if !cfg.prefs.backup_webdav || accounts.is_empty() {
        return;
    }
    let prefix = profiles::backup_prefix(&cfg.active_profile);
    let ts = ts_filename();
    let sent = serde_json::to_string_pretty(state)
        .map_err(Error::from)
        .and_then(|body| Ok((make_client()?, body)))
        .map(|(client, body)| {
            let mut all = true;
            for account in &accounts {
                if let Err(e) = backup_dav_upload(&client, account, (&prefix, &ts), &body) {
                    report!("backup: {e}");
                    all = false;
                } else if let Err(e) = purge_dav_backups(&client, account, &prefix) {
                    report!("backup: {e}");
                }
            }
            all
        });
    if !matches!(sent, Ok(true))
        && let Err(e) = write_atomic(&failed_backup_mark(cfg), "")
    {
        report!("backup: {e}");
    }
}

fn failed_backup_mark(cfg: &Config) -> std::path::PathBuf {
    sibling(&data_path(cfg), ".backup-failed")
}

/// Whether the last backup sent to the servers failed, telling it only once.
pub fn take_failed_backup(cfg: &Config) -> bool {
    std::fs::remove_file(failed_backup_mark(cfg)).is_ok()
}

// ── HTTP client ───────────────────────────────────────────────────────────────

pub fn make_client() -> Result<reqwest::blocking::Client, Error> {
    let builder = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if super::config::plain_http(attempt.url()) {
                attempt.error("redirect to plain HTTP")
            } else if attempt.previous().len() > 10 {
                attempt.error("too many redirects")
            } else {
                attempt.follow()
            }
        }));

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

    builder.build().map_err(|e| Error::from(e).at("client"))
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
    Cloud(Cloud, String),
}

impl Source {
    /// `Ok(None)` when the file does not exist yet.
    fn read(
        &self,
        client: &reqwest::blocking::Client,
        name: &str,
    ) -> Result<Option<String>, Error> {
        match self {
            Source::Dav(account) => {
                prepare_folder(client, account)?;
                let url = account.file_url(name);
                let resp = client
                    .get(&url)
                    .basic_auth(&account.user, Some(&account.pass))
                    .send()
                    .map_err(|e| Error::from(e).at(url.clone()))?;
                if resp.status() == reqwest::StatusCode::NOT_FOUND {
                    return Ok(None);
                }
                if !resp.status().is_success() {
                    return Err(Error::status(resp.status()).at(url.clone()));
                }
                crate::limits::read_text(resp)
                    .map(Some)
                    .map_err(|e| Error::from(e).at(url.clone()))
            }
            Source::Cloud(cloud, token) => cloud.download(client, token, name),
        }
    }

    fn write(
        &self,
        client: &reqwest::blocking::Client,
        name: &str,
        body: &str,
    ) -> Result<(), Error> {
        match self {
            Source::Dav(account) => {
                prepare_folder(client, account)?;
                let url = account.file_url(name);
                let resp = client
                    .put(&url)
                    .basic_auth(&account.user, Some(&account.pass))
                    .header("Content-Type", "application/json")
                    .body(body.to_string())
                    .send()
                    .map_err(|e| Error::from(e).at(url.clone()))?;
                if matches!(resp.status().as_u16(), 200 | 201 | 204) {
                    Ok(())
                } else {
                    Err(Error::status(resp.status()).at(url.clone()))
                }
            }
            Source::Cloud(cloud, token) => cloud.upload(client, token, name, body),
        }
    }
}

fn sources(cfg: &Config) -> Vec<Source> {
    let mut sources: Vec<Source> = cfg.accounts().into_iter().map(Source::Dav).collect();
    sources.extend(
        Cloud::ALL
            .into_iter()
            .filter(|cloud| cfg.connected(*cloud))
            .map(|cloud| Source::Cloud(cloud, cloud.token(cfg).to_string())),
    );
    sources
}

pub fn cloud_fetch(
    cloud: Cloud,
    client: &reqwest::blocking::Client,
    token: &str,
    name: &str,
) -> Result<Option<AppState>, Error> {
    cloud
        .download(client, token, name)?
        .map(|text| serde_json::from_str(&text).map_err(|e| Error::from(e).at(cloud.name())))
        .transpose()
}

impl Source {
    /// Names the place a reference copy belongs to, without keeping its token.
    fn id(&self) -> String {
        match self {
            Source::Dav(account) => format!("dav {} {}", account.user, account.folder_url()),
            // Not the token: a service may replace it at any time
            Source::Cloud(cloud, _) => cloud.key().to_string(),
        }
    }
}

/// FNV-1a, as used in the names given by earlier versions.
fn fingerprint(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The data as last agreed with each server.
type References = BTreeMap<String, serde_json::Value>;

fn reference_file(cfg: &Config) -> std::path::PathBuf {
    sibling(&data_path(cfg), ".sync")
}

fn read_references(cfg: &Config) -> References {
    let mut references = std::fs::read_to_string(reference_file(cfg))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    for cloud in Cloud::ALL {
        adopt_old_name(&mut references, cloud, cloud.token(cfg));
    }
    references
}

/// Earlier versions named a cloud reference after its token. The one matching the
/// current token is taken over, or else the only one there is.
fn adopt_old_name(references: &mut References, cloud: Cloud, token: &str) {
    if token.is_empty() || references.contains_key(cloud.key()) {
        return;
    }
    let prefix = format!("{} ", cloud.key());
    let exact = format!("{prefix}{:016x}", fingerprint(token));
    let mut old = references.keys().filter(|name| name.starts_with(&prefix));
    let found = if references.contains_key(&exact) {
        Some(exact)
    } else {
        match (old.next(), old.next()) {
            (Some(only), None) => Some(only.clone()),
            _ => None,
        }
    };
    if let Some(reference) = found.and_then(|name| references.remove(&name)) {
        references.insert(cloud.key().to_string(), reference);
    }
}

/// Drops what was agreed with a cloud, in every profile: another account may follow.
pub fn forget_references(cfg: &Config, cloud: Cloud) {
    let prefix = format!("{} ", cloud.key());
    for profile in &cfg.profiles {
        let cfg = cfg.for_profile(&profile.slug);
        let mut references = read_references(&cfg);
        let before = references.len();
        references.retain(|name, _| name != cloud.key() && !name.starts_with(&prefix));
        if references.len() != before {
            write_references(&cfg, &references);
        }
    }
}

fn write_references(cfg: &Config, references: &References) {
    let path = reference_file(cfg);
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| serde_json::to_string(references).map_err(std::io::Error::other))
        .and_then(|text| write_atomic(&path, &text));
    if let Err(e) = written {
        report!("sync: {e}");
    }
}

/// The reference of one server after a conflict was settled in favour of either side:
/// the server value becomes the agreed one, so that the next exchange asks nothing.
pub fn settle_reference(cfg: &Config, conflict: &SyncConflict) {
    let mut references = read_references(cfg);
    if let Some(base) = references.get_mut(&conflict.source) {
        merge::patch(base, &conflict.change.path, conflict.change.remote.as_ref());
        write_references(cfg, &references);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SyncConflict {
    source: String,
    pub change: merge::Conflict,
}

/// What the servers hold, read before anything is merged.
pub struct Reading {
    client: reqwest::blocking::Client,
    /// Most recently written first; `None` when there is no data yet
    servers: Vec<(Source, Option<AppState>)>,
    error: Option<Error>,
}

pub fn sync_read(cfg: &Config) -> Result<Reading, Error> {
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

    let mut servers = Vec::new();
    let mut error = None;
    for (_, source) in ordered {
        let state = source.read(&client, &data).and_then(|text| {
            text.map(|t| {
                serde_json::from_str::<AppState>(&t)
                    .map(|mut state| {
                        state.migrate();
                        state
                    })
                    .map_err(Error::from)
            })
            .transpose()
        });
        match state {
            Ok(state) => servers.push((source, state)),
            // Left untouched: it cannot be merged
            Err(e) => error = Some(e),
        }
    }
    Ok(Reading {
        client,
        servers,
        error,
    })
}

struct Upload {
    source: Source,
    /// `None` when the server already holds it
    body: Option<String>,
    reference: serde_json::Value,
}

/// The outcome of a merge: what to keep here and what to send.
pub struct Merged {
    pub state: AppState,
    pub conflicts: Vec<SyncConflict>,
    client: reqwest::blocking::Client,
    uploads: Vec<Upload>,
    error: Option<Error>,
}

impl Reading {
    fn has_data(&self) -> bool {
        self.servers.iter().any(|(_, state)| state.is_some())
    }

    /// `local` is `None` when this device has no data yet. `opened_with` is what a profile
    /// held when it was opened: on a device that never synchronised, the servers win over
    /// it, but not over what was changed since.
    pub fn merge(
        self,
        cfg: &Config,
        local: Option<&AppState>,
        opened_with: Option<&AppState>,
    ) -> Result<Merged, Error> {
        let references = match local {
            Some(_) => read_references(cfg),
            None => References::new(),
        };
        let known = |source: &Source| references.get(&source.id());
        let newest = self.servers.iter().find_map(|(_, state)| state.as_ref());
        let never_synced = sources(cfg).iter().all(|source| known(source).is_none());
        let mut state = match (local, newest) {
            (None, Some(remote)) => remote.clone(),
            (Some(local), Some(remote)) => match opened_with {
                Some(seen) if never_synced => {
                    merge::split(&merge::canonical(seen)?, local, remote)?.local
                }
                _ => local.clone(),
            },
            (Some(local), None) => local.clone(),
            (None, None) => AppState::with_defaults(),
        };
        // First what each server changed, then what each one has to receive
        for (source, remote) in &self.servers {
            if let (Some(base), Some(remote)) = (known(source), remote) {
                state = merge::split(base, &state, remote)?.local;
            }
        }
        let mut conflicts = Vec::new();
        let mut uploads = Vec::new();
        for (source, remote) in self.servers {
            let id = source.id();
            let (sent, reference) = match (references.get(&id), &remote) {
                (Some(base), Some(remote)) => {
                    let parts = merge::split(base, &state, remote)?;
                    conflicts.extend(parts.conflicts.into_iter().map(|change| SyncConflict {
                        source: id.clone(),
                        change,
                    }));
                    (parts.remote, parts.base)
                }
                _ => (state.clone(), merge::canonical(&state)?),
            };
            let value = |s: &AppState| serde_json::to_value(s).map_err(Error::from);
            let unchanged = match &remote {
                Some(remote) => value(remote)? == value(&sent)?,
                None => false,
            };
            let body = (!unchanged)
                .then(|| serde_json::to_string_pretty(&sent).map_err(Error::from))
                .transpose()?;
            uploads.push(Upload {
                source,
                body,
                reference,
            });
        }
        Ok(Merged {
            state,
            conflicts,
            client: self.client,
            uploads,
            error: self.error,
        })
    }
}

impl Merged {
    /// False when a server could not be read, and its conflicts are therefore unknown.
    pub fn complete(&self) -> bool {
        self.error.is_none()
    }

    /// Sends to the servers what they miss. The local copy must be saved first.
    pub fn push(self, cfg: &Config) -> Result<(), Error> {
        let marker = marker_body(now_ts());
        let marker_name = profiles::marker_file(&cfg.active_profile);
        let data_name = profiles::data_file(&cfg.active_profile);
        let mut references = read_references(cfg);
        let mut error = self.error;
        for upload in self.uploads {
            let saved = upload.body.as_ref().map_or(Ok(()), |body| {
                upload
                    .source
                    .write(&self.client, &data_name, body)
                    .and_then(|()| upload.source.write(&self.client, &marker_name, &marker))
            });
            match saved {
                Ok(()) => {
                    references.insert(upload.source.id(), upload.reference);
                }
                Err(e) => error = Some(e),
            }
        }
        write_references(cfg, &references);
        error.map_or(Ok(()), Err)
    }
}

/// Opens a profile: merges the local copy with the servers and updates both.
/// Fails when no server holds any data.
pub fn sync_load(cfg: &Config) -> Result<(AppState, Vec<SyncConflict>), Error> {
    let reading = sync_read(cfg)?;
    if !reading.has_data() {
        return Err(reading
            .error
            .unwrap_or_else(|| t!("no_source").into_owned().into()));
    }
    let local = load_local(cfg).map(|mut state| {
        state.migrate();
        state
    });
    let merged = reading.merge(cfg, local.as_ref(), local.as_ref())?;
    if let Some(local) = &local
        && merge::removes(local, &merged.state)
    {
        backup_local_fn(cfg, local);
    }
    save_local(cfg, &merged.state).map_err(Error::from)?;
    let (state, conflicts) = (merged.state.clone(), merged.conflicts.clone());
    if let Err(e) = merged.push(cfg) {
        report!("sync: {e}");
    }
    Ok((state, conflicts))
}

#[cfg(test)]
pub fn sync_save(cfg: &Config, state: &AppState) -> Result<(), Error> {
    let merged = sync_read(cfg)?.merge(cfg, Some(state), None)?;
    save_local(cfg, &merged.state).map_err(Error::from)?;
    merged.push(cfg)
}

/// Sends the local data of a profile the source has never seen.
fn upload_missing(client: &reqwest::blocking::Client, source: &Source, cfg: &Config) {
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
        report!("profiles: {e}");
    }
}

/// Merges the profile list of every reachable source and writes it back where it differs.
pub fn sync_profiles(cfg: &Config, main_is_empty: bool) -> Result<Vec<Profile>, Error> {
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
                            last_err = Some(format!("{}: invalid", profiles::INDEX_FILE).into());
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
                report!("profiles: {e}");
            }
        }
    }
    Ok(merged)
}

pub fn dav_test(account: &DavAccount) -> Result<(), Error> {
    validate_dav_url(&account.url)?;
    let client = make_client()?;
    let send = |method: reqwest::Method, url: String| {
        client
            .request(method, url)
            .basic_auth(&account.user, Some(&account.pass))
            .send()
            .map(|resp| resp.status())
            .map_err(|e| Error::from(e).at(account.url.clone()))
    };
    let file = account.file_url(&profiles::data_file(profiles::MAIN));
    let mut status = send(reqwest::Method::HEAD, file)?;
    // No data yet: the folder must still be there or be creatable, as for a sync
    if status == reqwest::StatusCode::NOT_FOUND {
        let mkcol =
            reqwest::Method::from_bytes(b"MKCOL").map_err(|e| Error::Other(e.to_string()))?;
        status = send(mkcol, account.folder_url())?;
        if status == reqwest::StatusCode::METHOD_NOT_ALLOWED {
            return Ok(());
        }
    }
    if status.is_success() {
        Ok(())
    } else {
        Err(Error::status(status).at(account.url.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_redirect_to_plain_http_is_refused() -> Result<(), Box<dyn std::error::Error>> {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}", listener.local_addr()?);
        let server = std::thread::spawn(move || -> std::io::Result<()> {
            let (mut stream, _) = listener.accept()?;
            let _ = stream.read(&mut [0; 4096])?;
            stream.write_all(
                b"HTTP/1.1 302 Found\r\nLocation: http://example.invalid/\r\nContent-Length: 0\r\n\r\n",
            )
        });
        let answer = make_client()?.get(url).send();
        server.join().map_err(|_| "server thread")??;
        assert!(answer.is_err_and(|e| e.is_redirect()));
        Ok(())
    }

    #[test]
    fn sync_marker_round_trips_and_rejects_garbage() {
        assert_eq!(marker_ts(&marker_body(1_700_000_000)), 1_700_000_000);
        assert_eq!(marker_ts("not json"), 0);
        assert_eq!(marker_ts("{}"), 0);
        assert_eq!(marker_ts("{\"ts\":\"soon\"}"), 0);
    }

    #[test]
    fn the_connection_test_fails_on_refused_credentials_and_wrong_addresses() -> Result<(), String>
    {
        let server = crate::test_dav::Server::start().map_err(|e| e.to_string())?;
        let account = |url: String| DavAccount {
            url,
            user: "u".into(),
            pass: "p".into(),
        };
        let good = account(server.url.clone());
        dav_test(&good)?;
        assert!(dav_test(&account(format!("{}/missing/dir", server.url))).is_err());
        for status in [401, 403] {
            server.store().refuse = Some(status);
            assert!(
                dav_test(&good).is_err_and(|e| e.to_string().contains(&format!("HTTP {status}")))
            );
        }
        Ok(())
    }

    #[test]
    fn only_the_backups_of_the_profile_are_listed() {
        let listing = "<d:multistatus><d:response><d:href>/x/backup/</d:href></d:response>\
            <d:response><d:href>/x/backup/oxyshop_2027-01-02_000000.json</d:href></d:response>\
            <D:response><D:href>/x/backup/oxyshop_2027-01-01_000000.json</D:href></D:response>\
            <d:response><d:href>/x/backup/oxyshop_p_a_2027-01-01_000000.json</d:href></d:response>\
            <d:response><d:href>/x/backup/notes.txt</d:href></d:response></d:multistatus>";
        assert_eq!(
            backup_names(listing, "oxyshop_"),
            [
                "oxyshop_2027-01-01_000000.json",
                "oxyshop_2027-01-02_000000.json"
            ]
        );
    }

    #[test]
    fn a_cloud_reference_does_not_depend_on_the_token() {
        let id = |token: &str| Source::Cloud(Cloud::OneDrive, token.into()).id();
        assert_eq!(id("first"), id("second"));
    }

    #[test]
    fn a_reference_named_after_a_token_is_taken_over() {
        let old = |token: &str| format!("onedrive {:016x}", fingerprint(token));
        let mut references = References::from([
            (old("now"), serde_json::json!(1)),
            (old("before"), serde_json::json!(2)),
        ]);
        adopt_old_name(&mut references, Cloud::OneDrive, "now");
        assert_eq!(references.get("onedrive"), Some(&serde_json::json!(1)));

        let mut references = References::from([(old("before"), serde_json::json!(2))]);
        adopt_old_name(&mut references, Cloud::OneDrive, "now");
        assert_eq!(references.get("onedrive"), Some(&serde_json::json!(2)));

        let mut references = References::from([
            (old("a"), serde_json::json!(1)),
            (old("b"), serde_json::json!(2)),
        ]);
        adopt_old_name(&mut references, Cloud::OneDrive, "now");
        assert!(!references.contains_key("onedrive"));
    }

    #[test]
    fn a_forgotten_cloud_leaves_the_other_references() {
        let mut cfg = Config::default();
        cfg.normalize_profiles();
        write_references(
            &cfg,
            &References::from([
                ("onedrive".into(), serde_json::json!(1)),
                ("dav u x".into(), serde_json::json!(2)),
            ]),
        );
        forget_references(&cfg, Cloud::OneDrive);
        assert_eq!(
            read_references(&cfg).keys().collect::<Vec<_>>(),
            ["dav u x"]
        );
    }
}
