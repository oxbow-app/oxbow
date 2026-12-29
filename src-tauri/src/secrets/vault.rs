use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::entries::Entries;
use super::{SecretError, SecretStore};

/// The account that holds every secret. References start with their kind (`connection:`, `ssh-tunnel:`,
/// `mcp-user:`), so none is named like it.
const VAULT_ACCOUNT: &str = "secrets";

/// A [`SecretStore`] that keeps every secret in one account, as a JSON object from reference to secret.
///
/// Used on macOS: without an Apple Team ID, the Keychain ties the permission to read an item to the exact build
/// of the app, so after each update it asks the user again for every item Oxbow reads. With one item, it asks
/// once per update instead of once per saved password.
///
/// Secrets saved by earlier versions, one account per reference, move into the vault the first time they are
/// read, and their old account is removed. The vault is read once per run and kept in memory.
pub struct Vault<E> {
    entries: E,
    secrets: Mutex<Option<BTreeMap<String, String>>>,
}

impl<E: Entries> Vault<E> {
    pub fn new(entries: E) -> Self {
        Self {
            entries,
            secrets: Mutex::default(),
        }
    }

    /// The vault's secrets, read from the store the first time. A failed read (the user denied access) is not
    /// kept, so the next call asks again.
    fn loaded(&self) -> Result<MutexGuard<'_, Option<BTreeMap<String, String>>>, SecretError> {
        let mut secrets = self.secrets.lock().unwrap_or_else(PoisonError::into_inner);
        if secrets.is_none() {
            let stored = match self.entries.read(VAULT_ACCOUNT)? {
                Some(json) => serde_json::from_str(&json).map_err(|_| SecretError::Backend {
                    operation: "read".into(),
                })?,
                None => BTreeMap::new(),
            };
            *secrets = Some(stored);
        }
        Ok(secrets)
    }

    /// Writes `updated` as the vault, removing its account when it is empty.
    fn save(&self, updated: &BTreeMap<String, String>) -> Result<(), SecretError> {
        if updated.is_empty() {
            return self.entries.remove(VAULT_ACCOUNT);
        }
        let json = serde_json::to_string(updated).map_err(|_| SecretError::Backend {
            operation: "store".into(),
        })?;
        self.entries.write(VAULT_ACCOUNT, &json)
    }

    /// Applies `change` to a copy of the vault and keeps it only once the store has it.
    fn update(
        &self,
        change: impl FnOnce(&mut BTreeMap<String, String>) -> bool,
    ) -> Result<(), SecretError> {
        let mut guard = self.loaded()?;
        let Some(secrets) = guard.as_mut() else {
            unreachable!("loaded() fills the vault");
        };
        let mut updated = secrets.clone();
        if change(&mut updated) {
            self.save(&updated)?;
            *secrets = updated;
        }
        Ok(())
    }
}

impl<E: Entries> SecretStore for Vault<E> {
    fn set(&self, reference: &str, secret: &str) -> Result<(), SecretError> {
        self.update(|secrets| {
            secrets.insert(reference.to_owned(), secret.to_owned());
            true
        })?;
        // A copy saved by an earlier version would otherwise keep the old secret around.
        self.entries.remove(reference)
    }

    fn get(&self, reference: &str) -> Result<Option<String>, SecretError> {
        if let Some(secret) = self
            .loaded()?
            .as_ref()
            .and_then(|secrets| secrets.get(reference))
        {
            return Ok(Some(secret.clone()));
        }
        let Some(secret) = self.entries.read(reference)? else {
            return Ok(None);
        };
        self.update(|secrets| {
            secrets.insert(reference.to_owned(), secret.clone());
            true
        })?;
        self.entries.remove(reference)?;
        Ok(Some(secret))
    }

    fn delete(&self, reference: &str) -> Result<(), SecretError> {
        self.update(|secrets| secrets.remove(reference).is_some())?;
        self.entries.remove(reference)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::MemoryEntries;
    use super::*;

    #[test]
    fn every_secret_lives_in_one_account() {
        let vault = Vault::new(MemoryEntries::default());
        vault.set("connection:a", "one").unwrap();
        vault.set("ssh-tunnel:a", "two").unwrap();
        vault.set("mcp-user:a", "three").unwrap();

        assert_eq!(vault.entries.accounts(), [VAULT_ACCOUNT]);
        let reopened = Vault::new(vault.entries);
        assert_eq!(
            reopened.get("ssh-tunnel:a").unwrap().as_deref(),
            Some("two")
        );
        assert_eq!(
            reopened.get("connection:a").unwrap().as_deref(),
            Some("one")
        );
    }

    #[test]
    fn the_vault_is_read_from_the_store_once() {
        let vault = Vault::new(MemoryEntries::default());
        vault.set("connection:a", "one").unwrap();
        vault.set("connection:b", "two").unwrap();
        let reopened = Vault::new(vault.entries);
        let before = reopened.entries.reads_of(VAULT_ACCOUNT);

        reopened.get("connection:a").unwrap();
        reopened.get("connection:b").unwrap();
        reopened.get("connection:a").unwrap();
        assert_eq!(reopened.entries.reads_of(VAULT_ACCOUNT) - before, 1);
    }

    #[test]
    fn a_secret_from_an_earlier_version_moves_into_the_vault() {
        let entries = MemoryEntries::default();
        entries.write("connection:a", "old").unwrap();
        let vault = Vault::new(entries);

        assert_eq!(vault.get("connection:a").unwrap().as_deref(), Some("old"));
        assert_eq!(vault.entries.accounts(), [VAULT_ACCOUNT]);
        let reopened = Vault::new(vault.entries);
        let before = reopened.entries.reads_of("connection:a");
        assert_eq!(
            reopened.get("connection:a").unwrap().as_deref(),
            Some("old")
        );
        assert_eq!(reopened.entries.reads_of("connection:a"), before);
    }

    #[test]
    fn a_missing_secret_is_none() {
        let vault = Vault::new(MemoryEntries::default());

        assert_eq!(vault.get("connection:a").unwrap(), None);
        assert!(vault.entries.accounts().is_empty());
    }

    #[test]
    fn setting_a_secret_removes_the_copy_of_an_earlier_version() {
        let entries = MemoryEntries::default();
        entries.write("connection:a", "old").unwrap();
        let vault = Vault::new(entries);
        vault.set("connection:a", "new").unwrap();

        assert_eq!(vault.entries.accounts(), [VAULT_ACCOUNT]);
        assert_eq!(vault.get("connection:a").unwrap().as_deref(), Some("new"));
    }

    #[test]
    fn delete_removes_the_secret_and_the_vault_once_empty() {
        let entries = MemoryEntries::default();
        entries.write("connection:b", "old").unwrap();
        let vault = Vault::new(entries);
        vault.set("connection:a", "one").unwrap();

        vault.delete("connection:a").unwrap();
        vault.delete("connection:b").unwrap();
        vault.delete("connection:missing").unwrap();

        assert!(vault.entries.accounts().is_empty());
        assert_eq!(vault.get("connection:a").unwrap(), None);
    }

    #[test]
    fn a_refused_read_is_tried_again() {
        let entries = MemoryEntries::default();
        Vault::new(&entries).set("connection:a", "one").unwrap();
        entries.refuse_reads(true);
        let vault = Vault::new(&entries);

        assert_eq!(vault.get("connection:a"), Err(SecretError::Unavailable));
        assert_eq!(
            vault.set("connection:b", "two"),
            Err(SecretError::Unavailable)
        );
        entries.refuse_reads(false);
        assert_eq!(vault.get("connection:a").unwrap().as_deref(), Some("one"));
    }

    #[test]
    fn a_failed_write_keeps_the_vault_as_stored() {
        let entries = MemoryEntries::default();
        let vault = Vault::new(&entries);
        vault.set("connection:a", "one").unwrap();
        entries.refuse_writes(true);

        assert!(vault.set("connection:a", "two").is_err());
        assert_eq!(vault.get("connection:a").unwrap().as_deref(), Some("one"));
    }

    #[test]
    fn an_unreadable_vault_is_an_error_and_is_left_alone() {
        let entries = MemoryEntries::default();
        entries.write(VAULT_ACCOUNT, "not json").unwrap();
        let vault = Vault::new(&entries);

        assert!(vault.get("connection:a").is_err());
        assert!(vault.set("connection:a", "one").is_err());
        assert_eq!(
            entries.read(VAULT_ACCOUNT).unwrap().as_deref(),
            Some("not json")
        );
    }
}
