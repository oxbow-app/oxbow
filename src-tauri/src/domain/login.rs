//! What the user a session logged in as may do.

use serde::Serialize;

/// The privileges that matter when an agent uses a login: whether it can change rows, and whether it can drop
/// or alter tables that already exist (creating new ones harms nothing that is there). `None` when the driver
/// cannot tell, such as MySQL privileges that come through roles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginPrivileges {
    /// The name the server knows the login by (`current_user`; MySQL's `CURRENT_USER()` without the host).
    pub user: String,
    pub writes_rows: Option<bool>,
    pub changes_tables: Option<bool>,
}
