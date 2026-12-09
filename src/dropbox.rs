use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use reqwest::blocking::Client;
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use url::{form_urlencoded, Url};

const APP_KEY: &str = "1qh95tklnpysky0";
const PORT: u16 = 53682;

const DONE_PAGE: &str = "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\">\
<title>Oxyshop</title><p style=\"font:18px sans-serif;text-align:center;margin-top:20vh\">✅ Oxyshop<br><br>\
You can close this page and go back to the app.</p>";

static ACCESS: Mutex<Option<Access>> = Mutex::new(None);

struct Access {
    refresh_token: String,
    access_token: String,
    expires: Instant,
}

pub struct Api {
    pub token_url: String,
    pub content_url: String,
}

impl Default for Api {
    fn default() -> Self {
        Self {
            token_url: "https://api.dropboxapi.com/oauth2/token".into(),
            content_url: "https://content.dropboxapi.com/2/files".into(),
        }
    }
}

pub struct Login {
    pub url: String,
    verifier: String,
    state: String,
    listeners: Vec<TcpListener>,
}

fn redirect_uri() -> String {
    format!("http://localhost:{PORT}/")
}

fn random_text() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// `localhost` can resolve to either loopback address, so listen on both.
fn listen() -> Result<Vec<TcpListener>, String> {
    let mut last = String::new();
    for _ in 0..10 {
        let mut listeners = Vec::new();
        for address in ["127.0.0.1", "::1"] {
            match TcpListener::bind((address, PORT)) {
                Ok(listener) => {
                    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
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
    Err(format!("port {PORT}: {last}"))
}

pub fn start() -> Result<Login, String> {
    let listeners = listen()?;
    let verifier = random_text()?;
    let state = random_text()?;
    let url = Url::parse_with_params(
        "https://www.dropbox.com/oauth2/authorize",
        [
            ("client_id", APP_KEY),
            ("response_type", "code"),
            ("redirect_uri", &redirect_uri()),
            ("code_challenge", &challenge(&verifier)),
            ("code_challenge_method", "S256"),
            ("token_access_type", "offline"),
            ("state", &state),
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(Login { url: url.into(), verifier, state, listeners })
}

/// Reads one browser request. `None` means it is not the answer we wait for.
fn answer(stream: TcpStream, state: &str) -> Option<Result<String, String>> {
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
    let value = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    let result = if value("state").as_deref() != Some(state) {
        None
    } else if let Some(code) = value("code") {
        Some(Ok(code))
    } else {
        value("error").map(Err)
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
    pub fn wait(&self, timeout: Duration, cancelled: impl Fn() -> bool) -> Result<Option<String>, String> {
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
                    Err(e) => return Err(e.to_string()),
                }
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        Err("timeout".into())
    }

    /// Trades the code for a long-lived refresh token.
    pub fn finish(&self, api: &Api, client: &Client, code: &str) -> Result<String, String> {
        let answer = token_request(
            api,
            client,
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("code_verifier", &self.verifier),
                ("client_id", APP_KEY),
                ("redirect_uri", &redirect_uri()),
            ],
        )?;
        answer["refresh_token"].as_str().map(String::from).ok_or_else(|| "no refresh token".into())
    }
}

fn token_request(api: &Api, client: &Client, fields: &[(&str, &str)]) -> Result<serde_json::Value, String> {
    let body = form_urlencoded::Serializer::new(String::new()).extend_pairs(fields).finish();
    let response = client
        .post(&api.token_url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    response.json().map_err(|e| e.to_string())
}

fn access_token(api: &Api, client: &Client, refresh_token: &str) -> Result<String, String> {
    let mut cached = ACCESS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(access) = cached.as_ref() {
        if access.refresh_token == refresh_token && Instant::now() < access.expires {
            return Ok(access.access_token.clone());
        }
    }
    let answer = token_request(
        api,
        client,
        &[("grant_type", "refresh_token"), ("refresh_token", refresh_token), ("client_id", APP_KEY)],
    )?;
    let access_token = answer["access_token"].as_str().ok_or("no access token")?.to_string();
    let lifetime = answer["expires_in"].as_u64().unwrap_or(0).saturating_sub(60);
    *cached = Some(Access {
        refresh_token: refresh_token.to_string(),
        access_token: access_token.clone(),
        expires: Instant::now() + Duration::from_secs(lifetime),
    });
    Ok(access_token)
}

/// `Ok(None)` when the file does not exist yet. `name` is relative to the app folder.
pub fn download(api: &Api, client: &Client, refresh_token: &str, name: &str) -> Result<Option<String>, String> {
    let token = access_token(api, client, refresh_token)?;
    let response = client
        .post(format!("{}/download", api.content_url))
        .bearer_auth(token)
        .header("Dropbox-API-Arg", serde_json::json!({ "path": format!("/{name}") }).to_string())
        .send()
        .map_err(|e| e.to_string())?;
    let status = response.status();
    let text = response.text().map_err(|e| e.to_string())?;
    if status.is_success() {
        Ok(Some(text))
    } else if status.as_u16() == 409 && text.contains("not_found") {
        Ok(None)
    } else {
        Err(format!("HTTP {status}"))
    }
}

pub fn upload(api: &Api, client: &Client, refresh_token: &str, name: &str, body: &str) -> Result<(), String> {
    let token = access_token(api, client, refresh_token)?;
    let argument = serde_json::json!({ "path": format!("/{name}"), "mode": "overwrite", "mute": true });
    let response = client
        .post(format!("{}/upload", api.content_url))
        .bearer_auth(token)
        .header("Dropbox-API-Arg", argument.to_string())
        .header("Content-Type", "application/octet-stream")
        .body(body.to_string())
        .send()
        .map_err(|e| e.to_string())?;
    if response.status().is_success() {
        Ok(())
    } else {
        Err(format!("HTTP {}", response.status()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn serve(answers: Vec<(&'static str, &'static str)>) -> (Api, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let api = Api { token_url: format!("{base}/token"), content_url: base };
        let server = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for (status, body) in answers {
                let mut reader = BufReader::new(listener.accept().unwrap().0);
                let mut head = String::new();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                    if line.len() <= 2 {
                        break;
                    }
                    head.push_str(&line);
                }
                let mut content = vec![0; length];
                reader.read_exact(&mut content).unwrap();
                requests.push(head + &String::from_utf8_lossy(&content));
                write!(
                    reader.get_mut(),
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
            requests
        });
        (api, server)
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
        let login = start().unwrap();
        assert!(login.url.contains("code_challenge_method=S256"));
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

    #[test]
    fn uploads_and_downloads_with_a_refreshed_token() {
        let (api, server) = serve(vec![
            ("200 OK", r#"{"access_token":"short","expires_in":14400}"#),
            ("200 OK", "{}"),
            ("200 OK", "content"),
            ("409 Conflict", r#"{"error_summary":"path/not_found/."}"#),
        ]);
        let client = Client::new();
        upload(&api, &client, "long", "oxyshop.json", "{}").unwrap();
        assert_eq!(download(&api, &client, "long", "oxyshop.json").unwrap().as_deref(), Some("content"));
        assert_eq!(download(&api, &client, "long", "missing.json").unwrap(), None);
        let requests = server.join().unwrap();
        assert!(requests[0].contains("grant_type=refresh_token&refresh_token=long"));
        assert!(requests[1].contains("Bearer short") && requests[1].contains("/oxyshop.json"));
    }
}
