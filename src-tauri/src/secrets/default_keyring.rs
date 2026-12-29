//! The Secret Service's default keyring, which a system may not have yet: GNOME creates it at the first login with
//! a password, not always before that. The keyring store fails on one that is missing, as if the service were not
//! there, and never creates it.

use secret_service::blocking::SecretService;
use secret_service::{EncryptionType, Error};

/// The label libsecret gives the default keyring it creates.
const LABEL: &str = "Default keyring";
const ALIAS: &str = "default";

/// Creates the default keyring if there is none, which shows the system's prompt for its password. True when it
/// was created, and so a failed write is worth trying again.
pub fn create_if_missing() -> bool {
    let Ok(service) = SecretService::connect(EncryptionType::Plain) else {
        return false;
    };
    if !matches!(service.get_default_collection(), Err(Error::NoResult)) {
        return false;
    }
    service.create_collection(LABEL, ALIAS).is_ok()
}
