use serde::Serialize;

use super::Cell;

pub type Row = Vec<Cell>;

/// What a finished statement reports once all its rows were streamed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuerySummary {
    pub rows_returned: u64,
    /// Set for statements that change data (`UPDATE`, `INSERT`, `DELETE`).
    pub rows_affected: Option<u64>,
    pub elapsed_ms: u64,
    /// The session time zone the zoned values of this result were rendered in; `None` for sessions without
    /// one. Each zoned value carries its own offset; this says which zone they were converted to.
    pub time_zone: Option<String>,
    /// The sink asked to stop, so the statement did not deliver all its rows.
    pub stopped_early: bool,
    /// What the server said besides the result (PostgreSQL notices, MySQL warnings), in arrival order and
    /// capped at [`MAX_SERVER_MESSAGES`].
    pub messages: Vec<ServerMessage>,
}

/// The most server messages one statement reports; the rest are dropped.
pub const MAX_SERVER_MESSAGES: usize = 100;

/// A notice, warning or note the server raised while a statement ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerMessage {
    /// As the server names it: `NOTICE`, `WARNING`, `INFO`, `DEBUG`, `LOG` (PostgreSQL); `Warning`, `Note`,
    /// `Error` (MySQL, from `SHOW WARNINGS`).
    pub severity: String,
    pub message: String,
    pub detail: Option<String>,
    pub hint: Option<String>,
    /// SQLSTATE (PostgreSQL) or the numeric error code (MySQL).
    pub code: Option<String>,
}
