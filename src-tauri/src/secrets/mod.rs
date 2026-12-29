//! Secret storage. Saved connections hold a reference; the secret itself lives behind [`SecretStore`].

#[cfg(target_os = "linux")]
mod default_keyring;
#[cfg(any(target_os = "macos", windows, target_os = "linux", test))]
mod entries;
mod error;
#[cfg(any(feature = "qa-secrets", test))]
mod file;
mod memory;
#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
mod native;
#[cfg(any(windows, target_os = "linux", test))]
mod per_entry;
#[cfg(test)]
mod testing;
mod unavailable;
#[cfg(any(target_os = "macos", test))]
mod vault;

pub use error::SecretError;
#[cfg(feature = "qa-secrets")]
pub use file::FileSecretStore;
pub use memory::InMemorySecretStore;
#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
pub use native::NativeSecretStore;
pub use unavailable::UnavailableSecretStore;

/// Where passwords live. The production implementation is the system's credential store (Keychain, Credential
/// Manager, Secret Service); tests use memory.
pub trait SecretStore: Send + Sync {
    /// Stores `secret` under `reference`, replacing any previous value.
    fn set(&self, reference: &str, secret: &str) -> Result<(), SecretError>;

    /// Returns the secret for `reference`, or `None` when there is none.
    fn get(&self, reference: &str) -> Result<Option<String>, SecretError>;

    /// Removes the secret for `reference`. Deleting a missing entry succeeds.
    fn delete(&self, reference: &str) -> Result<(), SecretError>;
}
