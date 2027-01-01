use crate::domain::data::AppState;
use crate::error::Error;
use reqwest::blocking::Client;
use reqwest::{Method, StatusCode};
use serde::Deserialize;
use url::Url;

const USER_AGENT: &str = concat!("Oxyshop/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Deserialize)]
pub struct Poll {
    pub token: String,
    pub endpoint: String,
}

#[derive(Debug, Deserialize)]
pub struct Login {
    pub poll: Poll,
    pub login: String,
}

#[derive(Debug, Deserialize)]
pub struct Credentials {
    pub server: String,
    #[serde(rename = "loginName")]
    pub login_name: String,
    #[serde(rename = "appPassword")]
    pub app_password: String,
}

pub fn normalize_server(input: &str) -> Option<String> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    let full = if input.contains("://") {
        input.to_string()
    } else {
        format!("https://{input}")
    };
    let url = web_url(&full).filter(|u| {
        u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none()
    })?;
    let base = url
        .as_str()
        .split("/index.php")
        .next()?
        .split("/remote.php")
        .next()?;
    Some(base.trim_end_matches('/').to_string())
}

fn web_url(raw: &str) -> Option<Url> {
    Url::parse(raw)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
        .filter(|u| !crate::storage::plain_http(u))
}

/// WebDAV address of `folder` in the user's files.
pub fn folder_url(server: &str, user: &str, folder: &str) -> Option<String> {
    let mut url = web_url(server)?;
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .extend(["remote.php", "dav", "files", user])
        .extend(folder.split('/').filter(|p| !p.trim().is_empty()))
        .push("");
    Some(url.to_string())
}

/// Server and folder of an existing Nextcloud WebDAV address, to prefill the form.
pub fn split_dav_url(raw: &str) -> Option<(String, String)> {
    let (server, rest) = raw.trim().split_once("/remote.php/")?;
    let folder = match rest.strip_prefix("dav/files/") {
        Some(r) => r.split_once('/').map_or("", |(_, f)| f),
        None => rest.strip_prefix("webdav")?,
    };
    let decoded: Vec<String> = folder
        .split('/')
        .filter(|p| !p.is_empty())
        .map(percent_decode)
        .collect();
    Some((server.to_string(), decoded.join("/")))
}

fn percent_decode(part: &str) -> String {
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| part.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn start(client: &Client, server: &str) -> Result<Login, Error> {
    let resp = client
        .post(format!("{server}/index.php/login/v2"))
        .header("User-Agent", USER_AGENT)
        .send()
        .map_err(Error::from)?;
    if !resp.status().is_success() {
        return Err(Error::status(resp.status()));
    }
    let login: Login = resp.json().map_err(Error::from)?;
    if web_url(&login.login).is_none() || web_url(&login.poll.endpoint).is_none() {
        return Err("invalid server answer".into());
    }
    Ok(login)
}

/// `None` while the user has not approved the connection in the browser yet.
pub fn poll(client: &Client, poll: &Poll) -> Result<Option<Credentials>, Error> {
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("token", &poll.token)
        .finish();
    let resp = client
        .post(&poll.endpoint)
        .header("User-Agent", USER_AGENT)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .map_err(Error::from)?;
    match resp.status() {
        StatusCode::NOT_FOUND => Ok(None),
        s if s.is_success() => resp.json().map(Some).map_err(Error::from),
        s => Err(Error::status(s)),
    }
}

/// Create the chosen folder when missing. The `oxyshop` folder inside it is left
/// to `storage::prepare_folder`.
pub fn ensure_folder(client: &Client, creds: &Credentials, folder: &str) -> Result<(), Error> {
    let mut path = String::new();
    let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.trim().is_empty()).collect();
    if parts
        .last()
        .is_some_and(|p| p.eq_ignore_ascii_case("oxyshop"))
    {
        parts.pop();
    }
    for part in parts {
        path = format!("{path}/{part}");
        let url = folder_url(&creds.server, &creds.login_name, &path).ok_or("invalid address")?;
        let mkcol = Method::from_bytes(b"MKCOL").map_err(|e| Error::Other(e.to_string()))?;
        let status = client
            .request(mkcol, url)
            .basic_auth(&creds.login_name, Some(&creds.app_password))
            .send()
            .map_err(Error::from)?
            .status();
        if !status.is_success() && status != StatusCode::METHOD_NOT_ALLOWED {
            return Err(Error::status(status).at(path.clone()));
        }
    }
    Ok(())
}

/// Data already stored in the folder. Any doubt is an error, so nothing gets overwritten.
pub fn fetch(
    client: &Client,
    creds: &Credentials,
    folder_url: &str,
    name: &str,
) -> Result<Option<AppState>, Error> {
    let resp = client
        .get(format!("{folder_url}{name}"))
        .basic_auth(&creds.login_name, Some(&creds.app_password))
        .send()
        .map_err(Error::from)?;
    match resp.status() {
        StatusCode::NOT_FOUND => Ok(None),
        s if s.is_success() => resp.json().map(Some).map_err(Error::from),
        s => Err(Error::status(s)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn server_input_is_normalized() {
        assert_eq!(
            normalize_server(" cloud.example.com/ ").unwrap(),
            "https://cloud.example.com"
        );
        assert_eq!(
            normalize_server("https://x.org/nc/index.php/apps").unwrap(),
            "https://x.org/nc"
        );
        assert_eq!(normalize_server("ftp://x.org"), None);
        assert_eq!(normalize_server("http://x.org"), None);
        assert_eq!(normalize_server("  "), None);
    }

    #[test]
    fn folder_address_is_encoded_and_split_back() {
        let url = folder_url("https://x.org/nc", "jo doe", "Apps/Mes courses").unwrap();
        assert_eq!(
            url,
            "https://x.org/nc/remote.php/dav/files/jo%20doe/Apps/Mes%20courses/"
        );
        assert_eq!(
            split_dav_url(&url).unwrap(),
            ("https://x.org/nc".into(), "Apps/Mes courses".into())
        );
        assert_eq!(
            split_dav_url("https://x.org/remote.php/webdav/Oxy/")
                .unwrap()
                .1,
            "Oxy"
        );
        assert_eq!(split_dav_url("https://dav.example.com/files/"), None);
    }

    fn serve(
        answers: Vec<(&'static str, String)>,
    ) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let base = server.clone();
        let handle = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for (status, body) in answers {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream);
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut len = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                }
                reader.read_exact(&mut vec![0; len]).unwrap();
                seen.push(first.trim().trim_end_matches(" HTTP/1.1").to_string());
                let body = body.replace("BASE", &base);
                write!(
                    reader.get_mut(),
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
            seen
        });
        (server, handle)
    }

    #[test]
    fn login_flow_against_a_fake_server() {
        let (server, handle) = serve(vec![
            (
                "200 OK",
                r#"{"poll":{"token":"t","endpoint":"BASE/poll"},"login":"BASE/go"}"#.into(),
            ),
            ("404 Not Found", String::new()),
            (
                "200 OK",
                r#"{"server":"BASE","loginName":"jo","appPassword":"p"}"#.into(),
            ),
            ("201 Created", String::new()),
            ("404 Not Found", String::new()),
        ]);
        let client = Client::builder().no_proxy().build().unwrap();
        let login = start(&client, &server).unwrap();
        assert!(poll(&client, &login.poll).unwrap().is_none());
        let creds = poll(&client, &login.poll).unwrap().unwrap();
        ensure_folder(&client, &creds, "Oxyon/oxyshop").unwrap();
        let url = folder_url(&creds.server, &creds.login_name, "Oxyon").unwrap();
        assert!(
            fetch(&client, &creds, &url, "oxyshop.json")
                .unwrap()
                .is_none()
        );
        assert_eq!(
            handle.join().unwrap(),
            vec![
                "POST /index.php/login/v2",
                "POST /poll",
                "POST /poll",
                "MKCOL /remote.php/dav/files/jo/Oxyon/",
                "GET /remote.php/dav/files/jo/Oxyon/oxyshop.json",
            ]
        );
    }
}
