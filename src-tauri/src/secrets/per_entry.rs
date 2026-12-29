use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use super::entries::Entries;
use super::{SecretError, SecretStore};

/// A [`SecretStore`] with one account per secret, named by its reference. Used where reading an account never
/// asks the user (the Credential Manager, the Secret Service).
///
/// Secrets read or written are kept in memory for the life of the process, so each is read at most once per run.
pub struct PerEntry<E> {
    entries: E,
    cache: Mutex<HashMap<String, Option<String>>>,
}

impl<E: Entries> PerEntry<E> {
    pub fn new(entries: E) -> Self {
        Self {
            entries,
            cache: Mutex::default(),
        }
    }

    fn remember(&self, reference: &str, secret: Option<String>) {
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(reference.to_owned(), secret);
    }
}

impl<E: Entries> SecretStore for PerEntry<E> {
    fn set(&self, reference: &str, secret: &str) -> Result<(), SecretError> {
        self.entries.write(reference, secret)?;
        self.remember(reference, Some(secret.to_owned()));
        Ok(())
    }

    fn get(&self, reference: &str) -> Result<Option<String>, SecretError> {
        let cached = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(reference)
            .cloned();
        if let Some(secret) = cached {
            return Ok(secret);
        }
        // A failed read is not cached, so the next attempt tries again.
        let secret = self.entries.read(reference)?;
        self.remember(reference, secret.clone());
        Ok(secret)
    }

    fn delete(&self, reference: &str) -> Result<(), SecretError> {
        self.entries.remove(reference)?;
        self.remember(reference, None);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::MemoryEntries;
    use super::*;

    #[test]
    fn each_secret_has_its_own_account() {
        let store = PerEntry::new(MemoryEntries::default());
        store.set("connection:a", "one").unwrap();
        store.set("connection:b", "two").unwrap();

        assert_eq!(store.entries.accounts(), ["connection:a", "connection:b"]);
    }

    #[test]
    fn a_secret_is_read_from_the_store_once() {
        let entries = MemoryEntries::default();
        entries.write("connection:a", "one").unwrap();
        let store = PerEntry::new(entries);

        assert_eq!(store.get("connection:a").unwrap().as_deref(), Some("one"));
        assert_eq!(store.get("connection:a").unwrap().as_deref(), Some("one"));
        assert_eq!(store.entries.reads(), 1);
    }

    #[test]
    fn a_refused_read_is_tried_again() {
        let entries = MemoryEntries::default();
        entries.write("connection:a", "one").unwrap();
        entries.refuse_reads(true);
        let store = PerEntry::new(entries);

        assert_eq!(store.get("connection:a"), Err(SecretError::Unavailable));
        store.entries.refuse_reads(false);
        assert_eq!(store.get("connection:a").unwrap().as_deref(), Some("one"));
    }

    #[test]
    fn delete_forgets_the_secret() {
        let store = PerEntry::new(MemoryEntries::default());
        store.set("connection:a", "one").unwrap();
        store.delete("connection:a").unwrap();

        assert_eq!(store.get("connection:a").unwrap(), None);
        assert!(store.entries.accounts().is_empty());
    }
}
