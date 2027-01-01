use crate::error::Error;
use crate::sync::oauth::{self, PORT, Provider};
use reqwest::blocking::Client;

const APP_KEY: &str = "1qh95tklnpysky0";

pub struct Api {
    pub provider: Provider,
    pub content_url: String,
}

impl Default for Api {
    fn default() -> Self {
        Self {
            provider: Provider {
                authorize_url: "https://www.dropbox.com/oauth2/authorize".into(),
                token_url: "https://api.dropboxapi.com/oauth2/token".into(),
                client_id: APP_KEY.into(),
                client_secret: None,
                redirect: format!("http://localhost:{PORT}/"),
                query: vec![("token_access_type", "offline")],
                vault: None,
            },
            content_url: "https://content.dropboxapi.com/2/files".into(),
        }
    }
}

/// `Ok(None)` when the file does not exist yet. `name` is relative to the app folder.
pub fn download(
    api: &Api,
    client: &Client,
    refresh_token: &str,
    name: &str,
) -> Result<Option<String>, Error> {
    let token = oauth::access_token(&api.provider, client, refresh_token)?;
    let response = client
        .post(format!("{}/download", api.content_url))
        .bearer_auth(token)
        .header(
            "Dropbox-API-Arg",
            serde_json::json!({ "path": format!("/{name}") }).to_string(),
        )
        .send()
        .map_err(Error::from)?;
    let status = response.status();
    let text = crate::limits::read_text(response)?;
    if status.is_success() {
        Ok(Some(text))
    } else if status.as_u16() == 409 && text.contains("not_found") {
        Ok(None)
    } else {
        Err(Error::status(status))
    }
}

pub fn upload(
    api: &Api,
    client: &Client,
    refresh_token: &str,
    name: &str,
    body: &str,
) -> Result<(), Error> {
    let token = oauth::access_token(&api.provider, client, refresh_token)?;
    let argument =
        serde_json::json!({ "path": format!("/{name}"), "mode": "overwrite", "mute": true });
    let response = client
        .post(format!("{}/upload", api.content_url))
        .bearer_auth(token)
        .header("Dropbox-API-Arg", argument.to_string())
        .header("Content-Type", "application/octet-stream")
        .body(body.to_string())
        .send()
        .map_err(Error::from)?;
    if response.status().is_success() {
        Ok(())
    } else {
        Err(Error::status(response.status()))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    pub fn serve(
        answers: Vec<(&'static str, &'static str)>,
    ) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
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
        (base, server)
    }

    #[test]
    fn uploads_and_downloads_with_a_refreshed_token() {
        let (base, server) = serve(vec![
            ("200 OK", r#"{"access_token":"short","expires_in":14400}"#),
            ("200 OK", "{}"),
            ("200 OK", "content"),
            ("409 Conflict", r#"{"error_summary":"path/not_found/."}"#),
        ]);
        let mut api = Api::default();
        api.provider.token_url = format!("{base}/token");
        api.content_url = base;
        let client = Client::new();
        upload(&api, &client, "long", "oxyshop.json", "{}").unwrap();
        assert_eq!(
            download(&api, &client, "long", "oxyshop.json")
                .unwrap()
                .as_deref(),
            Some("content")
        );
        assert_eq!(
            download(&api, &client, "long", "missing.json").unwrap(),
            None
        );
        let requests = server.join().unwrap();
        assert!(requests[0].contains("grant_type=refresh_token&refresh_token=long"));
        assert!(requests[1].contains("Bearer short") && requests[1].contains("/oxyshop.json"));
    }
}
