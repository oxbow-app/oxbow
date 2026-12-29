use super::SecretError;

/// Raw access to the accounts filed under Oxbow's service in a credential store, each holding one string. The
/// [`SecretStore`](super::SecretStore) implementations decide which account holds which secret.
pub trait Entries: Send + Sync {
    /// The value of `account`, or `None` when there is no such account.
    fn read(&self, account: &str) -> Result<Option<String>, SecretError>;

    /// Stores `value` in `account`, creating or replacing it.
    fn write(&self, account: &str, value: &str) -> Result<(), SecretError>;

    /// Removes `account`. Removing a missing account succeeds.
    fn remove(&self, account: &str) -> Result<(), SecretError>;
}
