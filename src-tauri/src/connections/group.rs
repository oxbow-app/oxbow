use serde::{Deserialize, Serialize};

/// A named folder of saved connections in the connection list.
///
/// Membership lives here, not on [`crate::domain::ConnectionConfig`], so saving a connection from its form
/// never moves it out of its group. `connection_ids` is also the order of the connections inside the group.
/// An id that names no saved connection is ignored by the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionGroup {
    pub id: String,
    pub name: String,
    /// Whether the user folded the group, remembered across launches.
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default)]
    pub connection_ids: Vec<String>,
}
