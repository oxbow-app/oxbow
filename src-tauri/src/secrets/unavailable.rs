use super::{SecretError, SecretStore};

/// The store used when the system has none Oxbow can open (a Linux desktop without a Secret Service, another
/// Unix). Every operation fails with [`SecretError::Unavailable`], so the app still starts and connections
/// without a saved password still work; saving one explains why it cannot.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnavailableSecretStore;

impl SecretStore for UnavailableSecretStore {
    fn set(&self, _reference: &str, _secret: &str) -> Result<(), SecretError> {
        Err(SecretError::Unavailable)
    }

    fn get(&self, _reference: &str) -> Result<Option<String>, SecretError> {
        Err(SecretError::Unavailable)
    }

    fn delete(&self, _reference: &str) -> Result<(), SecretError> {
        Err(SecretError::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_reports_the_store_as_unavailable() {
        let store = UnavailableSecretStore;
        assert_eq!(store.set("ref", "secret"), Err(SecretError::Unavailable));
        assert_eq!(store.get("ref"), Err(SecretError::Unavailable));
        assert_eq!(store.delete("ref"), Err(SecretError::Unavailable));
    }
}
