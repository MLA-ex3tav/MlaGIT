use std::collections::HashMap;
use std::sync::Mutex;

use crate::domain::error::AppResult;

pub mod cli_import;
pub mod keyring_store;

pub use keyring_store::KeyringStore;

pub const GITHUB_PAT: &str = "github/pat";
pub const GITHUB_LOGIN: &str = "github/login";

/// Credential storage abstraction. Implementations must never fall back to
/// plaintext files: if the OS store is unavailable, the call fails loudly.
pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> AppResult<Option<String>>;
    fn set(&self, key: &str, value: &str) -> AppResult<()>;
    fn delete(&self, key: &str) -> AppResult<()>;
}

/// In-memory store used by tests and by the E2E harness.
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn get(&self, key: &str) -> AppResult<Option<String>> {
        let guard = self.0.lock().expect("memory store poisoned");
        Ok(guard.get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> AppResult<()> {
        let mut guard = self.0.lock().expect("memory store poisoned");
        guard.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, key: &str) -> AppResult<()> {
        let mut guard = self.0.lock().expect("memory store poisoned");
        guard.remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_roundtrip_and_delete() {
        let store = MemoryStore::default();
        assert_eq!(store.get(GITHUB_PAT).unwrap(), None);
        store.set(GITHUB_PAT, "ghp_test").unwrap();
        assert_eq!(store.get(GITHUB_PAT).unwrap().as_deref(), Some("ghp_test"));
        store.delete(GITHUB_PAT).unwrap();
        assert_eq!(store.get(GITHUB_PAT).unwrap(), None);
    }

    #[test]
    fn overwrite_keeps_latest_value() {
        let store = MemoryStore::default();
        store.set(GITHUB_PAT, "old").unwrap();
        store.set(GITHUB_PAT, "new").unwrap();
        assert_eq!(store.get(GITHUB_PAT).unwrap().as_deref(), Some("new"));
    }
}
