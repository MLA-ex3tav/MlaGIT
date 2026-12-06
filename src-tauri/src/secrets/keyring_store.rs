use keyring::Entry;

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::secrets::SecretStore;

pub const SERVICE: &str = "MlaGIT";

/// Windows Credential Manager (or the platform equivalent) backed store.
pub struct KeyringStore {
    service: &'static str,
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyringStore {
    pub fn new() -> Self {
        Self { service: SERVICE }
    }

    fn entry(&self, key: &str) -> AppResult<Entry> {
        Entry::new(self.service, key).map_err(keychain_unavailable)
    }
}

fn keychain_unavailable(err: keyring::Error) -> AppError {
    AppError::new(ErrorCode::AuthMissing, "el keychain del sistema no está disponible")
        .with_details(err.to_string())
}

impl SecretStore for KeyringStore {
    fn get(&self, key: &str) -> AppResult<Option<String>> {
        match self.entry(key)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(keychain_unavailable(err)),
        }
    }

    fn set(&self, key: &str, value: &str) -> AppResult<()> {
        self.entry(key)?
            .set_password(value)
            .map_err(keychain_unavailable)
    }

    fn delete(&self, key: &str) -> AppResult<()> {
        match self.entry(key)?.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(keychain_unavailable(err)),
        }
    }
}
