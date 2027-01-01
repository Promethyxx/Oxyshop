use crate::error::Error;
use crate::sync::oauth::{self, PORT, Provider};
use reqwest::blocking::Client;

const CLIENT_ID: &str = "3b492fd7-f16b-4471-9403-a2feef663a59";

pub struct Api {
    pub provider: Provider,
    pub root: String,
}

impl Default for Api {
    fn default() -> Self {
        Self {
            provider: Provider {
                authorize_url: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize"
                    .into(),
                token_url: "https://login.microsoftonline.com/common/oauth2/v2.0/token".into(),
                client_id: CLIENT_ID.into(),
                client_secret: None,
                redirect: format!("http://localhost:{PORT}/"),
                query: vec![("scope", "Files.ReadWrite.AppFolder offline_access")],
                vault: Some("onedrive"),
            },
            root: "https://graph.microsoft.com/v1.0/me/drive/special/approot".into(),
        }
    }
}

/// A path as Graph reads it after the colon: every byte but the unreserved ones is escaped.
fn encode(path: &str) -> String {
    let mut out = String::new();
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn item(api: &Api, name: &str) -> String {
    format!("{}:/{}", api.root, encode(name))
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
        .get(format!("{}:/content", item(api, name)))
        .bearer_auth(token)
        .send()
        .map_err(Error::from)?;
    let status = response.status();
    if status.as_u16() == 404 {
        return Ok(None);
    }
    if !status.is_success() {
        return Err(Error::status(status));
    }
    crate::limits::read_text(response)
        .map(Some)
        .map_err(Error::from)
}

pub fn upload(
    api: &Api,
    client: &Client,
    refresh_token: &str,
    name: &str,
    body: &str,
) -> Result<(), Error> {
    let token = oauth::access_token(&api.provider, client, refresh_token)?;
    let response = client
        .put(format!(
            "{}:/content?@microsoft.graph.conflictBehavior=replace",
            item(api, name)
        ))
        .bearer_auth(token)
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
mod tests {
    use super::*;
    use crate::sync::dropbox::tests::serve;

    fn api(base: &str) -> Api {
        let mut api = Api::default();
        api.provider.token_url = format!("{base}/token");
        api.provider.vault = None;
        api.root = format!("{base}/root");
        api
    }

    #[test]
    fn paths_are_escaped_after_the_colon() {
        assert_eq!(
            encode("profiles/épargne 1/a#b.json"),
            "profiles/%C3%A9pargne%201/a%23b.json"
        );
    }

    #[test]
    fn uploads_and_downloads_in_the_app_folder() {
        let (base, server) = serve(vec![
            ("200 OK", r#"{"access_token":"short","expires_in":3600}"#),
            ("200 OK", "{}"),
            ("200 OK", "content"),
            ("404 Not Found", r#"{"error":{"code":"itemNotFound"}}"#),
        ]);
        let api = api(&base);
        let client = Client::new();
        upload(&api, &client, "od-long", "oxyshop.json", "{\"a\":1}").unwrap();
        assert_eq!(
            download(&api, &client, "od-long", "oxyshop.json")
                .unwrap()
                .as_deref(),
            Some("content")
        );
        assert_eq!(
            download(&api, &client, "od-long", "missing.json").unwrap(),
            None
        );
        let requests = server.join().unwrap();
        assert!(requests[0].contains("grant_type=refresh_token&refresh_token=od-long"));
        assert!(
            requests[1].starts_with(
                "PUT /root:/oxyshop.json:/content?@microsoft.graph.conflictBehavior=replace"
            ) && requests[1].contains("Bearer short")
                && requests[1].ends_with("{\"a\":1}")
        );
        assert!(requests[2].starts_with("GET /root:/oxyshop.json:/content "));
        assert!(requests[3].starts_with("GET /root:/missing.json:/content "));
    }

    #[test]
    fn keeps_the_refresh_token_the_service_issues() {
        let (base, server) = serve(vec![
            (
                "200 OK",
                r#"{"access_token":"A","expires_in":3600,"refresh_token":"od-new"}"#,
            ),
            ("200 OK", "one"),
            ("200 OK", "two"),
        ]);
        let api = api(&base);
        let client = Client::new();
        download(&api, &client, "od-old", "a.json").unwrap();
        assert_eq!(oauth::latest("od-old"), "od-new");
        download(&api, &client, "od-old", "b.json").unwrap();
        assert_eq!(server.join().unwrap().len(), 3);
    }
}
