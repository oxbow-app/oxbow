use serde::Serialize;

/// Why a secret could not be stored, read or removed.
///
/// Messages are fixed text: they never include the secret or the backend's raw error.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SecretError {
    /// The secret store is not available (none on the system, locked, or access denied by the user).
    #[error("the secret store is not available")]
    Unavailable,
    /// The store refused or failed the operation.
    #[error("the secret store failed to {operation} the secret")]
    Backend { operation: String },
}
