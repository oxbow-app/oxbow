use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use super::{SecretError, SecretStore};

/// A [`SecretStore`] that keeps secrets in a plain JSON file. Only builds with the `qa-secrets` feature use it:
/// a test build run unattended against local test databases, which the system's store would stop with an access
/// prompt after every rebuild. Released builds never enable the feature, so they never write a password in clear.
pub struct FileSecretStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl FileSecretStore {
    /// A store kept in `path`, created on the first secret saved.
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            lock: Mutex::new(()),
        }
    }

    fn guard(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn read(&self) -> Result<BTreeMap<String, String>, SecretError> {
        match std::fs::read_to_string(&self.path) {
            Ok(json) => serde_json::from_str(&json).map_err(|_| backend("read")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(_) => Err(backend("read")),
        }
    }

    fn write(&self, secrets: &BTreeMap<String, String>) -> Result<(), SecretError> {
        let json = serde_json::to_string_pretty(secrets).map_err(|_| backend("store"))?;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|_| backend("store"))?;
        }
        std::fs::write(&self.path, json).map_err(|_| backend("store"))
    }
}

fn backend(operation: &str) -> SecretError {
    SecretError::Backend {
        operation: operation.to_owned(),
    }
}

// Manual `Debug` so a secret can never be printed.
impl std::fmt::Debug for FileSecretStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileSecretStore")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl SecretStore for FileSecretStore {
    fn set(&self, reference: &str, secret: &str) -> Result<(), SecretError> {
        let _guard = self.guard();
        let mut secrets = self.read()?;
        secrets.insert(reference.to_owned(), secret.to_owned());
        self.write(&secrets)
    }

    fn get(&self, reference: &str) -> Result<Option<String>, SecretError> {
        let _guard = self.guard();
        Ok(self.read()?.get(reference).cloned())
    }

    fn delete(&self, reference: &str) -> Result<(), SecretError> {
        let _guard = self.guard();
        let mut secrets = self.read()?;
        if secrets.remove(reference).is_some() {
            self.write(&secrets)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, FileSecretStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = FileSecretStore::new(dir.path().join("qa").join("secrets.json"));
        (dir, store)
    }

    #[test]
    fn a_secret_survives_reopening_the_file() {
        let (dir, store) = store();
        store.set("connection:a", "one").unwrap();

        let reopened = FileSecretStore::new(dir.path().join("qa").join("secrets.json"));

        assert_eq!(
            reopened.get("connection:a").unwrap().as_deref(),
            Some("one")
        );
    }

    #[test]
    fn a_missing_file_holds_no_secrets() {
        let (_dir, store) = store();

        assert_eq!(store.get("connection:a").unwrap(), None);
        assert!(store.delete("connection:a").is_ok());
    }

    #[test]
    fn delete_removes_only_that_secret() {
        let (_dir, store) = store();
        store.set("connection:a", "one").unwrap();
        store.set("connection:b", "two").unwrap();
        store.delete("connection:a").unwrap();

        assert_eq!(store.get("connection:a").unwrap(), None);
        assert_eq!(store.get("connection:b").unwrap().as_deref(), Some("two"));
    }

    #[test]
    fn debug_output_does_not_contain_secrets() {
        let (_dir, store) = store();
        store.set("ref", "hunter2").unwrap();

        assert!(!format!("{store:?}").contains("hunter2"));
    }
}
