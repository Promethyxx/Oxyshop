use super::config::{DavAccount, DavConfig, validate_dav_url};
use super::local::{backup_local_fn, load_local, ts_filename};
use crate::data::AppState;
use crate::profiles::{self, Profile};
use crate::{dropbox, google, onedrive};
use std::sync::Mutex;

/// Create the `oxyshop` folder and its backup folder when missing, once per run.
pub fn prepare_folder(
    client: &reqwest::blocking::Client,
    account: &DavAccount,
) -> Result<(), String> {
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
    let mkcol = reqwest::Method::from_bytes(b"MKCOL").map_err(|e| e.to_string())?;
    for url in [folder.clone(), format!("{folder}backup/")] {
        let status = client
            .request(mkcol.clone(), &url)
            .basic_auth(&account.user, Some(&account.pass))
            .send()
            .map_err(|e| format!("{url} — {e}"))?
            .status();
        // 405: the folder is already there
        if !status.is_success() && status != reqwest::StatusCode::METHOD_NOT_ALLOWED {
            return Err(format!("{url} — HTTP {status}"));
        }
    }
    READY.lock().unwrap_or_else(|e| e.into_inner()).push(key);
    Ok(())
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
                    if let Err(e) = prepare_folder(&client, account) {
                        eprintln!("backup: {e}");
                        continue;
                    }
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
    OneDrive(String),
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
                prepare_folder(client, account)?;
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
            Source::OneDrive(token) => {
                onedrive::download(&onedrive::Api::default(), client, token, name)
                    .map_err(|e| format!("OneDrive — {e}"))
            }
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
                prepare_folder(client, account)?;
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
            Source::OneDrive(token) => {
                onedrive::upload(&onedrive::Api::default(), client, token, name, body)
                    .map_err(|e| format!("OneDrive — {e}"))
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
    if cfg.has_onedrive() {
        sources.push(Source::OneDrive(cfg.onedrive_token.clone()));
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

pub fn onedrive_fetch(
    client: &reqwest::blocking::Client,
    token: &str,
    name: &str,
) -> Result<Option<AppState>, String> {
    onedrive::download(&onedrive::Api::default(), client, token, name)
        .and_then(|text| {
            text.map(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
                .transpose()
        })
        .map_err(|e| format!("OneDrive — {e}"))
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
    let send = |method: reqwest::Method, url: String| {
        client
            .request(method, url)
            .basic_auth(&account.user, Some(&account.pass))
            .send()
            .map(|resp| resp.status())
            .map_err(|e| format!("{} — {}", account.url, e))
    };
    let file = account.file_url(&profiles::data_file(profiles::MAIN));
    let mut status = send(reqwest::Method::HEAD, file)?;
    // No data yet: the folder must still be there or be creatable, as for a sync
    if status == reqwest::StatusCode::NOT_FOUND {
        let mkcol = reqwest::Method::from_bytes(b"MKCOL").map_err(|e| e.to_string())?;
        status = send(mkcol, account.folder_url())?;
        if status == reqwest::StatusCode::METHOD_NOT_ALLOWED {
            return Ok(());
        }
    }
    if status.is_success() {
        Ok(())
    } else {
        Err(format!("{} — HTTP {}", account.url, status.as_u16()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert!(dav_test(&good).is_err_and(|e| e.ends_with(&format!("HTTP {status}"))));
        }
        Ok(())
    }
}
