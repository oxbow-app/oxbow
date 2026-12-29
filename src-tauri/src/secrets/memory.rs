use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use super::{SecretError, SecretStore};

/// A [`SecretStore`] that keeps secrets in process memory. For tests and previews.
#[derive(Default)]
pub struct InMemorySecretStore {
    secrets: Mutex<HashMap<String, String>>,
}

impl InMemorySecretStore {
    /// Creates an empty store.
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, String>> {
        // A poisoned lock only means another thread panicked; the map is still consistent.
        self.secrets.lock().unwrap_or_else(|e| e.into_inner())
    }
}

// Manual `Debug` so a secret can never be printed.
impl std::fmt::Debug for InMemorySecretStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InMemorySecretStore")
            .field("entries", &self.lock().len())
            .finish()
    }
}

impl SecretStore for InMemorySecretStore {
    fn set(&self, reference: &str, secret: &str) -> Result<(), SecretError> {
        self.lock().insert(reference.to_owned(), secret.to_owned());
        Ok(())
    }

    fn get(&self, reference: &str) -> Result<Option<String>, SecretError> {
        Ok(self.lock().get(reference).cloned())
    }

    fn delete(&self, reference: &str) -> Result<(), SecretError> {
        self.lock().remove(reference);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_returns_what_was_set() {
        let store = InMemorySecretStore::new();
        store.set("ref", "hunter2").unwrap();

        assert_eq!(store.get("ref").unwrap().as_deref(), Some("hunter2"));
    }

    #[test]
    fn get_of_a_missing_reference_is_none() {
        let store = InMemorySecretStore::new();

        assert_eq!(store.get("nope").unwrap(), None);
    }

    #[test]
    fn set_replaces_the_previous_secret() {
        let store = InMemorySecretStore::new();
        store.set("ref", "old").unwrap();
        store.set("ref", "new").unwrap();

        assert_eq!(store.get("ref").unwrap().as_deref(), Some("new"));
    }

    #[test]
    fn delete_removes_the_secret() {
        let store = InMemorySecretStore::new();
        store.set("ref", "x").unwrap();
        store.delete("ref").unwrap();

        assert_eq!(store.get("ref").unwrap(), None);
    }

    #[test]
    fn delete_of_a_missing_reference_is_ok() {
        assert!(InMemorySecretStore::new().delete("nope").is_ok());
    }

    #[test]
    fn debug_output_does_not_contain_secrets() {
        let store = InMemorySecretStore::new();
        store.set("ref", "hunter2").unwrap();

        assert!(!format!("{store:?}").contains("hunter2"));
    }

    #[test]
    fn errors_serialize_with_a_kind_tag() {
        let value = serde_json::to_value(SecretError::Unavailable).unwrap();

        assert_eq!(value, serde_json::json!({ "kind": "unavailable" }));
    }
}
