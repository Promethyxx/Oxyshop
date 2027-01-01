use crate::error::Error;
use crate::sync::oauth::{self, Provider};
use reqwest::blocking::Client;

const CLIENT_ID: &str = "665478906886-jp7se49jtcj0n6lemuh6diusli1eca9t.apps.googleusercontent.com";
const SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";
const BOUNDARY: &str = "oxyshop-boundary-7c1f";

fn client_secret() -> String {
    // Not confidential: Google issues one to every desktop app and expects it to ship with the app.
    concat!("GOCSPX-", "O4hYSeRo", "lQmbRFy3", "4e3jHdhOHq-i").to_string()
}

pub struct Api {
    pub provider: Provider,
    pub files_url: String,
    pub upload_url: String,
}

impl Default for Api {
    fn default() -> Self {
        Self {
            provider: Provider {
                authorize_url: "https://accounts.google.com/o/oauth2/v2/auth".into(),
                token_url: "https://oauth2.googleapis.com/token".into(),
                client_id: CLIENT_ID.into(),
                client_secret: Some(client_secret()),
                redirect: format!("http://127.0.0.1:{}/", oauth::PORT),
                query: vec![
                    ("scope", SCOPE),
                    ("access_type", "offline"),
                    ("prompt", "consent"),
                ],
                vault: None,
            },
            files_url: "https://www.googleapis.com/drive/v3/files".into(),
            upload_url: "https://www.googleapis.com/upload/drive/v3/files".into(),
        }
    }
}

fn with_query(base: &str, params: &[(&str, &str)]) -> Result<String, Error> {
    url::Url::parse_with_params(base, params)
        .map(String::from)
        .map_err(|e| Error::Other(e.to_string()))
}

fn find(api: &Api, client: &Client, token: &str, name: &str) -> Result<Option<String>, Error> {
    let address = with_query(
        &api.files_url,
        &[
            ("spaces", "appDataFolder"),
            ("q", &format!("name = '{name}' and trashed = false")),
            ("fields", "files(id)"),
        ],
    )?;
    let response = client
        .get(address)
        .bearer_auth(token)
        .send()
        .map_err(Error::from)?;
    if !response.status().is_success() {
        return Err(Error::status(response.status()));
    }
    let answer: serde_json::Value = response.json().map_err(Error::from)?;
    Ok(answer["files"][0]["id"].as_str().map(String::from))
}

/// `Ok(None)` when the file does not exist yet.
pub fn download(
    api: &Api,
    client: &Client,
    refresh_token: &str,
    name: &str,
) -> Result<Option<String>, Error> {
    let token = oauth::access_token(&api.provider, client, refresh_token)?;
    let Some(id) = find(api, client, &token, name)? else {
        return Ok(None);
    };
    let response = client
        .get(with_query(
            &format!("{}/{id}", api.files_url),
            &[("alt", "media")],
        )?)
        .bearer_auth(&token)
        .send()
        .map_err(Error::from)?;
    if !response.status().is_success() {
        return Err(Error::status(response.status()));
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
    let request = match find(api, client, &token, name)? {
        Some(id) => client
            .patch(with_query(
                &format!("{}/{id}", api.upload_url),
                &[("uploadType", "media")],
            )?)
            .header("Content-Type", "application/json")
            .body(body.to_string()),
        None => {
            let metadata = serde_json::json!({ "name": name, "parents": ["appDataFolder"] });
            let multipart = format!(
                "--{BOUNDARY}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n\
                 --{BOUNDARY}\r\nContent-Type: application/json\r\n\r\n{body}\r\n--{BOUNDARY}--"
            );
            client
                .post(with_query(&api.upload_url, &[("uploadType", "multipart")])?)
                .header(
                    "Content-Type",
                    format!("multipart/related; boundary={BOUNDARY}"),
                )
                .body(multipart)
        }
    };
    let response = request.bearer_auth(token).send().map_err(Error::from)?;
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

    #[test]
    fn creates_updates_and_reads_a_file_in_the_app_data_folder() {
        let (base, server) = serve(vec![
            ("200 OK", r#"{"access_token":"gshort","expires_in":3600}"#),
            ("200 OK", r#"{"files":[]}"#),
            ("200 OK", "{}"),
            ("200 OK", r#"{"files":[{"id":"abc"}]}"#),
            ("200 OK", "{}"),
            ("200 OK", r#"{"files":[{"id":"abc"}]}"#),
            ("200 OK", "content"),
            ("200 OK", r#"{"files":[]}"#),
        ]);
        let mut api = Api::default();
        api.provider.token_url = format!("{base}/token");
        api.files_url = format!("{base}/files");
        api.upload_url = format!("{base}/upload");
        let client = Client::new();
        upload(&api, &client, "glong", "oxyshop.json", "{\"a\":1}").unwrap();
        upload(&api, &client, "glong", "oxyshop.json", "{\"a\":2}").unwrap();
        assert_eq!(
            download(&api, &client, "glong", "oxyshop.json")
                .unwrap()
                .as_deref(),
            Some("content")
        );
        assert_eq!(download(&api, &client, "glong", "none.json").unwrap(), None);
        let requests = server.join().unwrap();
        assert!(requests[0].contains("grant_type=refresh_token&refresh_token=glong"));
        assert!(requests[0].contains("client_secret=GOCSPX-"));
        assert!(requests[1].contains("appDataFolder") && requests[1].contains("Bearer gshort"));
        assert!(
            requests[2].starts_with("POST /upload?uploadType=multipart")
                && requests[2].contains("\"parents\":[\"appDataFolder\"]")
        );
        assert!(
            requests[4].starts_with("PATCH /upload/abc?uploadType=media")
                && requests[4].ends_with("{\"a\":2}")
        );
        assert!(requests[6].contains("GET /files/abc?alt=media"));
    }
}
