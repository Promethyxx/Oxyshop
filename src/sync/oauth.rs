use crate::error::Error;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::blocking::Client;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use url::{Url, form_urlencoded};

pub const PORT: u16 = 53682;

const DONE_PAGE: &str = "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\">\
<title>Oxyshop</title><p style=\"font:18px sans-serif;text-align:center;margin-top:20vh\">✅ Oxyshop<br><br>\
You can close this page and go back to the app.</p>";

static ACCESS: Mutex<Vec<Access>> = Mutex::new(Vec::new());

/// Refresh tokens a service replaced, by the one they replace.
static RENEWED: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

struct Access {
    client_id: String,
    refresh_token: String,
    access_token: String,
    expires: Instant,
}

pub struct Provider {
    pub authorize_url: String,
    pub token_url: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub redirect: String,
    pub query: Vec<(&'static str, &'static str)>,
    /// Vault account that keeps the refresh token when the service replaces it.
    pub vault: Option<&'static str>,
}

pub struct Login {
    pub url: String,
    verifier: String,
    state: String,
    listeners: Vec<TcpListener>,
}

fn random_text() -> Result<String, Error> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| Error::Other(e.to_string()))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// `localhost` can resolve to either loopback address, so listen on both.
fn listen() -> Result<Vec<TcpListener>, Error> {
    let mut last = String::new();
    for _ in 0..10 {
        let mut listeners = Vec::new();
        for address in ["127.0.0.1", "::1"] {
            match TcpListener::bind((address, PORT)) {
                Ok(listener) => {
                    listener.set_nonblocking(true).map_err(Error::from)?;
                    listeners.push(listener);
                }
                Err(e) => last = e.to_string(),
            }
        }
        if !listeners.is_empty() {
            return Ok(listeners);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!("port {PORT}: {last}").into())
}

pub fn start(provider: &Provider) -> Result<Login, Error> {
    let listeners = listen()?;
    let verifier = random_text()?;
    let state = random_text()?;
    let mut params = vec![
        ("client_id", provider.client_id.as_str()),
        ("response_type", "code"),
        ("redirect_uri", provider.redirect.as_str()),
        ("code_challenge_method", "S256"),
        ("state", state.as_str()),
    ];
    let code_challenge = challenge(&verifier);
    params.push(("code_challenge", code_challenge.as_str()));
    params.extend(provider.query.iter().copied());
    let url = Url::parse_with_params(&provider.authorize_url, params)
        .map_err(|e| Error::Other(e.to_string()))?;
    Ok(Login {
        url: url.into(),
        verifier,
        state,
        listeners,
    })
}

/// Reads one browser request. `None` means it is not the answer we wait for.
fn answer(stream: TcpStream, state: &str) -> Option<Result<String, Error>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut header = String::new();
    while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
        header.clear();
    }

    let target = line.split_whitespace().nth(1)?;
    let url = Url::parse("http://localhost").ok()?.join(target).ok()?;
    let value = |name: &str| {
        url.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    };
    let result = if value("state").as_deref() != Some(state) {
        None
    } else if let Some(code) = value("code") {
        Some(Ok(code))
    } else {
        value("error").map(|e| Err(e.into()))
    };

    let (status, body) = match result {
        Some(_) => ("200 OK", DONE_PAGE),
        None => ("404 Not Found", ""),
    };
    let _ = write!(
        reader.get_mut(),
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    result
}

impl Login {
    /// Waits for the browser to come back. `Ok(None)` when cancelled.
    pub fn wait(
        &self,
        timeout: Duration,
        cancelled: impl Fn() -> bool,
    ) -> Result<Option<String>, Error> {
        let started = Instant::now();
        while started.elapsed() < timeout {
            if cancelled() {
                return Ok(None);
            }
            for listener in &self.listeners {
                match listener.accept() {
                    Ok((stream, _)) => {
                        if let Some(result) = answer(stream, &self.state) {
                            return result.map(Some);
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                    Err(e) => return Err(e.into()),
                }
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        Err("timeout".into())
    }

    /// Trades the code for a long-lived refresh token.
    pub fn finish(
        &self,
        provider: &Provider,
        client: &Client,
        code: &str,
    ) -> Result<String, Error> {
        let answer = token_request(
            provider,
            client,
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("code_verifier", &self.verifier),
                ("redirect_uri", &provider.redirect),
            ],
        )?;
        answer["refresh_token"]
            .as_str()
            .map(String::from)
            .ok_or_else(|| "no refresh token".into())
    }
}

fn token_request(
    provider: &Provider,
    client: &Client,
    fields: &[(&str, &str)],
) -> Result<serde_json::Value, Error> {
    let mut all: Vec<(&str, &str)> = fields.to_vec();
    all.push(("client_id", &provider.client_id));
    if let Some(secret) = &provider.client_secret {
        all.push(("client_secret", secret));
    }
    let body = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(all)
        .finish();
    let response = client
        .post(&provider.token_url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .map_err(Error::from)?;
    if !response.status().is_success() {
        return Err(Error::status(response.status()));
    }
    response.json().map_err(Error::from)
}

/// The refresh token to use in place of `refresh_token`, which a service may have replaced.
pub fn latest(refresh_token: &str) -> String {
    let renewed = RENEWED.lock().unwrap_or_else(|e| e.into_inner());
    renewed
        .get(refresh_token)
        .map_or_else(|| refresh_token.to_string(), Clone::clone)
}

fn renew(provider: &Provider, old: &str, new: &str) {
    {
        let mut renewed = RENEWED.lock().unwrap_or_else(|e| e.into_inner());
        for value in renewed.values_mut().filter(|v| v.as_str() == old) {
            *value = new.to_string();
        }
        renewed.insert(old.to_string(), new.to_string());
    }
    if let Some(account) = provider.vault {
        crate::storage::store_token(account, new);
    }
}

pub fn access_token(
    provider: &Provider,
    client: &Client,
    refresh_token: &str,
) -> Result<String, Error> {
    let mut refresh_token = latest(refresh_token);
    let mut cached = ACCESS.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    cached.retain(|a| a.expires > now);
    if let Some(a) = cached
        .iter()
        .find(|a| a.client_id == provider.client_id && a.refresh_token == refresh_token)
    {
        return Ok(a.access_token.clone());
    }
    let answer = token_request(
        provider,
        client,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh_token),
        ],
    )?;
    let access_token = answer["access_token"]
        .as_str()
        .ok_or("no access token")?
        .to_string();
    if let Some(next) = answer["refresh_token"]
        .as_str()
        .filter(|next| !next.is_empty() && *next != refresh_token)
    {
        renew(provider, &refresh_token, next);
        refresh_token = next.to_string();
    }
    let lifetime = answer["expires_in"]
        .as_u64()
        .unwrap_or(0)
        .saturating_sub(60);
    cached.push(Access {
        client_id: provider.client_id.clone(),
        refresh_token,
        access_token: access_token.clone(),
        expires: now + Duration::from_secs(lifetime),
    });
    Ok(access_token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn provider() -> Provider {
        Provider {
            authorize_url: "https://example.com/authorize".into(),
            token_url: String::new(),
            client_id: "id".into(),
            client_secret: None,
            redirect: format!("http://localhost:{PORT}/"),
            query: vec![("scope", "files")],
            vault: None,
        }
    }

    #[test]
    fn pkce_challenge_is_url_safe_sha256() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbHUkwH-JrJlkrEE2S-QZI"),
            "y1F4IPPxcVuAW2KEQCr-kfeyfc9_wiTLnMnR0mKPHzw"
        );
    }

    #[test]
    fn browser_comes_back_with_the_code() {
        let login = start(&provider()).unwrap();
        assert!(
            login.url.contains("code_challenge_method=S256") && login.url.contains("scope=files")
        );
        let state = login.state.clone();
        let browser = std::thread::spawn(move || {
            let visit = |target: String| {
                let mut stream = TcpStream::connect(("127.0.0.1", PORT)).unwrap();
                write!(stream, "GET {target} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
                let mut page = String::new();
                stream.read_to_string(&mut page).unwrap();
                page
            };
            assert!(visit("/?code=forged&state=wrong".into()).starts_with("HTTP/1.1 404"));
            assert!(visit(format!("/?code=abc123&state={state}")).starts_with("HTTP/1.1 200"));
        });
        let code = login.wait(Duration::from_secs(5), || false).unwrap();
        browser.join().unwrap();
        assert_eq!(code.as_deref(), Some("abc123"));
    }
}
