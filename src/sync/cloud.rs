use crate::storage::Config;
use crate::sync::dropbox;
use crate::sync::google;
use crate::sync::oauth::Provider;
use crate::sync::onedrive;
use reqwest::blocking::Client;

#[derive(Clone, Copy, PartialEq)]
pub enum Cloud {
    Dropbox,
    Google,
    OneDrive,
}

impl Cloud {
    pub const ALL: [Cloud; 3] = [Cloud::Dropbox, Cloud::Google, Cloud::OneDrive];

    pub fn name(self) -> &'static str {
        match self {
            Cloud::Dropbox => "Dropbox",
            Cloud::Google => "Google Drive",
            Cloud::OneDrive => "OneDrive",
        }
    }

    /// Stable name used for the vault accounts and the reference copies.
    pub fn key(self) -> &'static str {
        match self {
            Cloud::Dropbox => "dropbox",
            Cloud::Google => "google",
            Cloud::OneDrive => "onedrive",
        }
    }

    pub fn provider(self) -> Provider {
        match self {
            Cloud::Dropbox => dropbox::Api::default().provider,
            Cloud::Google => google::Api::default().provider,
            Cloud::OneDrive => onedrive::Api::default().provider,
        }
    }

    pub fn token(self, config: &Config) -> &str {
        match self {
            Cloud::Dropbox => &config.servers.dropbox_token,
            Cloud::Google => &config.servers.google_token,
            Cloud::OneDrive => &config.servers.onedrive_token,
        }
    }

    pub fn token_mut(self, config: &mut Config) -> &mut String {
        match self {
            Cloud::Dropbox => &mut config.servers.dropbox_token,
            Cloud::Google => &mut config.servers.google_token,
            Cloud::OneDrive => &mut config.servers.onedrive_token,
        }
    }

    /// `Ok(None)` when the file does not exist yet.
    pub fn download(
        self,
        client: &Client,
        token: &str,
        name: &str,
    ) -> Result<Option<String>, String> {
        match self {
            Cloud::Dropbox => dropbox::download(&dropbox::Api::default(), client, token, name),
            Cloud::Google => google::download(&google::Api::default(), client, token, name),
            Cloud::OneDrive => onedrive::download(&onedrive::Api::default(), client, token, name),
        }
        .map_err(|e| format!("{} — {e}", self.name()))
    }

    pub fn upload(
        self,
        client: &Client,
        token: &str,
        name: &str,
        body: &str,
    ) -> Result<(), String> {
        match self {
            Cloud::Dropbox => dropbox::upload(&dropbox::Api::default(), client, token, name, body),
            Cloud::Google => google::upload(&google::Api::default(), client, token, name, body),
            Cloud::OneDrive => {
                onedrive::upload(&onedrive::Api::default(), client, token, name, body)
            }
        }
        .map_err(|e| format!("{} — {e}", self.name()))
    }
}
