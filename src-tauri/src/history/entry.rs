use serde::{Deserialize, Serialize};

/// One statement that ran (or failed) in a query tab, as kept in the query history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub sql: String,
    /// The saved connection it ran on.
    pub connection_id: String,
    /// When it started, in milliseconds since the Unix epoch.
    pub executed_at_ms: u64,
    pub duration_ms: u64,
    /// Rows returned, or rows affected for a statement that changes data; `None` when it failed.
    pub rows: Option<u64>,
    /// The error message when the statement failed; `None` when it succeeded.
    pub error: Option<String>,
}
