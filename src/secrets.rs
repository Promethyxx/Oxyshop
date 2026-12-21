use keyring_core::{CredentialStore, Entry, Error};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const SERVICE: &str = "io.github.promethyxx.oxyshop";

pub struct Vault {
    store: Option<Arc<CredentialStore>>,
    known: Mutex<HashMap<String, String>>,
    insecure: AtomicBool,
}

impl Vault {
    pub fn new(store: Option<Arc<CredentialStore>>) -> Self {
        let insecure = AtomicBool::new(store.is_none());
        Self {
            store,
            known: Mutex::default(),
            insecure,
        }
    }

    pub fn system() -> &'static Vault {
        static VAULT: OnceLock<Vault> = OnceLock::new();
        VAULT
            .get_or_init(|| Vault::new(system_store().map_err(|e| eprintln!("keystore: {e}")).ok()))
    }

    pub fn insecure(&self) -> bool {
        self.insecure.load(Ordering::Relaxed)
    }

    /// Fills an empty `secret` from the keystore. Returns true when the secret
    /// was found in clear text and still has to be sealed.
    pub fn open(&self, account: &str, secret: &mut String) -> bool {
        if !secret.is_empty() {
            return true;
        }
        let Some(entry) = self.entry(account) else {
            return false;
        };
        match entry.get_password() {
            Ok(value) => {
                self.remember(account, &value);
                *secret = value;
            }
            Err(Error::NoEntry) => self.remember(account, ""),
            Err(e) => self.fail(&e),
        }
        false
    }

    /// Moves `secret` into the keystore and empties it. It is left untouched
    /// when the keystore refuses it, so that it is never lost.
    pub fn seal(&self, account: &str, secret: &mut String) {
        let known = self
            .known
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(account)
            .cloned();
        if secret.is_empty() {
            if known.is_some_and(|k| !k.is_empty()) {
                self.forget(account);
            }
            return;
        }
        if known.as_deref() == Some(secret.as_str()) {
            secret.clear();
            return;
        }
        let Some(entry) = self.entry(account) else {
            return;
        };
        match entry.set_password(secret) {
            Ok(()) => {
                self.remember(account, secret);
                secret.clear();
            }
            Err(e) => self.fail(&e),
        }
    }

    pub fn forget(&self, account: &str) {
        let Some(entry) = self.entry(account) else {
            return;
        };
        match entry.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => self.remember(account, ""),
            Err(e) => self.fail(&e),
        }
    }

    fn entry(&self, account: &str) -> Option<Entry> {
        let store = self.store.as_ref()?;
        Entry::new_in_store(store, SERVICE, account)
            .map_err(|e| self.fail(&e))
            .ok()
    }

    fn remember(&self, account: &str, value: &str) {
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        known.insert(account.to_string(), value.to_string());
    }

    fn fail(&self, error: &Error) {
        eprintln!("keystore: {error}");
        self.insecure.store(true, Ordering::Relaxed);
    }
}

#[cfg(all(not(test), target_os = "windows"))]
fn system_store() -> keyring_core::Result<Arc<CredentialStore>> {
    let store: Arc<CredentialStore> = windows_native_keyring_store::Store::new()?;
    Ok(store)
}

#[cfg(all(not(test), target_os = "linux"))]
fn system_store() -> keyring_core::Result<Arc<CredentialStore>> {
    let store: Arc<CredentialStore> = zbus_secret_service_keyring_store::Store::new()?;
    Ok(store)
}

#[cfg(all(not(test), target_os = "macos"))]
fn system_store() -> keyring_core::Result<Arc<CredentialStore>> {
    let store: Arc<CredentialStore> = apple_native_keyring_store::keychain::Store::new()?;
    Ok(store)
}

#[cfg(all(not(test), target_os = "android"))]
fn system_store() -> keyring_core::Result<Arc<CredentialStore>> {
    let store: Arc<CredentialStore> = android_native_keyring_store::Store::new()?;
    Ok(store)
}

#[cfg(all(
    not(test),
    not(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "macos",
        target_os = "android"
    ))
))]
fn system_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Err(Error::NoDefaultStore)
}

#[cfg(test)]
fn system_store() -> keyring_core::Result<Arc<CredentialStore>> {
    let store: Arc<CredentialStore> = keyring_core::mock::Store::new()?;
    Ok(store)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault() -> Vault {
        let store: Arc<CredentialStore> = keyring_core::mock::Store::new().unwrap();
        Vault::new(Some(store))
    }

    #[test]
    fn seals_then_opens() {
        let vault = vault();
        let mut secret = "hunter2".to_string();
        assert!(vault.open("a", &mut secret));
        vault.seal("a", &mut secret);
        assert!(secret.is_empty());
        assert!(!vault.open("a", &mut secret));
        assert_eq!(secret, "hunter2");
        assert!(!vault.insecure());
    }

    #[test]
    fn erasing_a_known_secret_deletes_it() {
        let vault = vault();
        vault.seal("a", &mut "hunter2".to_string());
        vault.seal("a", &mut String::new());
        let mut secret = String::new();
        vault.open("a", &mut secret);
        assert!(secret.is_empty());
    }

    #[test]
    fn an_empty_value_never_deletes_a_secret_that_was_not_read() {
        let store: Arc<CredentialStore> = keyring_core::mock::Store::new().unwrap();
        Vault::new(Some(store.clone())).seal("a", &mut "hunter2".to_string());
        let vault = Vault::new(Some(store));
        vault.seal("a", &mut String::new());
        let mut secret = String::new();
        vault.open("a", &mut secret);
        assert_eq!(secret, "hunter2");
    }

    #[test]
    fn without_keystore_the_secret_stays() {
        let vault = Vault::new(None);
        let mut secret = "hunter2".to_string();
        vault.seal("a", &mut secret);
        assert_eq!(secret, "hunter2");
        assert!(vault.insecure());
    }
}
