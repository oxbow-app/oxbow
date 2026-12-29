use std::sync::Arc;

use keyring_core::{CredentialStore, Entry, Error};

use super::entries::Entries;
#[cfg(not(target_os = "macos"))]
use super::per_entry::PerEntry;
#[cfg(target_os = "macos")]
use super::vault::Vault;
use super::{SecretError, SecretStore};

/// A [`SecretStore`] backed by the system's credential store: the login Keychain on macOS, the Credential
/// Manager on Windows, the Secret Service (GNOME Keyring, KWallet) on Linux. Only an ignored test touches
/// the real store; the logic it delegates to is tested in memory.
///
/// On macOS every secret goes in one Keychain item ([`Vault`]), so the Keychain asks once per update instead of
/// once per saved password. Elsewhere reading never asks, and each secret keeps its own entry ([`PerEntry`]): the
/// Credential Manager caps an entry at 2560 bytes, which one entry for every secret could outgrow.
#[derive(Clone)]
pub struct NativeSecretStore {
    inner: Arc<dyn SecretStore>,
}

impl NativeSecretStore {
    /// Opens the system's store, filing secrets under `service` (the app's identifier, `dev.oxbow.desktop` for
    /// the released app). The store is held here, not set as keyring-core's global default.
    pub fn new(service: &str) -> Result<Self, SecretError> {
        let store = open_store().map_err(|error| map_error(&error, "open"))?;
        Ok(Self {
            inner: secrets_in(KeyringEntries {
                store,
                service: service.to_owned(),
            }),
        })
    }
}

// Manual `Debug`: the inner store has none, and there is nothing worth printing.
impl std::fmt::Debug for NativeSecretStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeSecretStore").finish_non_exhaustive()
    }
}

#[cfg(target_os = "macos")]
fn secrets_in(entries: KeyringEntries) -> Arc<dyn SecretStore> {
    Arc::new(Vault::new(entries))
}

#[cfg(not(target_os = "macos"))]
fn secrets_in(entries: KeyringEntries) -> Arc<dyn SecretStore> {
    Arc::new(PerEntry::new(entries))
}

/// The accounts under Oxbow's service in the system's store.
struct KeyringEntries {
    store: Arc<CredentialStore>,
    service: String,
}

impl KeyringEntries {
    fn entry(&self, account: &str, operation: &str) -> Result<Entry, SecretError> {
        self.store
            .build(&self.service, account, None)
            .map_err(|error| map_error(&error, operation))
    }
}

impl Entries for KeyringEntries {
    fn read(&self, account: &str) -> Result<Option<String>, SecretError> {
        match self.entry(account, "read")?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(map_error(&error, "read")),
        }
    }

    fn write(&self, account: &str, value: &str) -> Result<(), SecretError> {
        let entry = self.entry(account, "store")?;
        match entry.set_password(value) {
            Err(Error::NoStorageAccess(_)) if create_missing_store() => entry.set_password(value),
            result => result,
        }
        .map_err(|error| map_error(&error, "store"))
    }

    fn remove(&self, account: &str) -> Result<(), SecretError> {
        match self.entry(account, "delete")?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(map_error(&error, "delete")),
        }
    }
}

#[cfg(target_os = "macos")]
fn open_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

#[cfg(windows)]
fn open_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

#[cfg(target_os = "linux")]
fn open_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(zbus_secret_service_keyring_store::Store::new()?)
}

#[cfg(target_os = "linux")]
fn create_missing_store() -> bool {
    super::default_keyring::create_if_missing()
}

#[cfg(not(target_os = "linux"))]
fn create_missing_store() -> bool {
    false
}

// The backend error is dropped on purpose: its text is not guaranteed to be free of secrets.
fn map_error(error: &Error, operation: &str) -> SecretError {
    match error {
        Error::NoDefaultStore | Error::NoStorageAccess(_) => SecretError::Unavailable,
        _ => SecretError::Backend {
            operation: operation.to_owned(),
        },
    }
}

impl SecretStore for NativeSecretStore {
    fn set(&self, reference: &str, secret: &str) -> Result<(), SecretError> {
        self.inner.set(reference, secret)
    }

    fn get(&self, reference: &str) -> Result<Option<String>, SecretError> {
        self.inner.get(reference)
    }

    fn delete(&self, reference: &str) -> Result<(), SecretError> {
        self.inner.delete(reference)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "writes to the system's credential store (on Linux, needs a Secret Service)"]
    fn a_secret_survives_a_round_trip_through_the_real_store() {
        let store = NativeSecretStore::new("dev.oxbow.secrets-test").unwrap();
        let reference = "connection:oxbow-native-store-test";

        store.set(reference, "secret").unwrap();
        let read = store.get(reference);
        store.delete(reference).unwrap();

        assert_eq!(read.unwrap().as_deref(), Some("secret"));
        assert_eq!(store.get(reference).unwrap(), None);
    }
}
