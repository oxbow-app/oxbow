//! What a data search takes and what it reports, as the frontend sends and reads them.

use serde::{Deserialize, Serialize};

use crate::domain::DriverError;

/// How a column's value must relate to the searched one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchMode {
    /// The whole value, as the engine compares it.
    Exact,
    /// Anywhere in the value, ignoring case.
    Contains,
}

/// One table to search: a PostgreSQL or SQLite schema, or a MySQL database, and the table's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchTable {
    pub schema: String,
    pub table: String,
}

/// What to look for, and in which columns besides text ones.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchOptions {
    pub value: String,
    pub mode: MatchMode,
    /// Also number columns, when the value can be part of a number.
    pub numbers: bool,
    /// Also columns of a UUID type, when the value can be part of a UUID.
    pub uuids: bool,
}

/// A search over `tables`, each given `table_timeout_seconds` at most.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    #[serde(flatten)]
    pub options: SearchOptions,
    pub tables: Vec<SearchTable>,
    pub table_timeout_seconds: u64,
}

/// How a search goes, table by table.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SearchEvent {
    /// Table `index` (from 0) of `total` is being searched.
    Searching {
        table: SearchTable,
        index: usize,
        total: usize,
    },
    /// `rows` rows of `table` hold the value; `more` when there are more than that, uncounted.
    /// `filter` is the condition that shows them in the table's tab.
    Matched {
        table: SearchTable,
        rows: u64,
        more: bool,
        filter: String,
    },
    /// `table` could not be searched.
    Skipped {
        table: SearchTable,
        reason: SkipReason,
    },
}

/// Why a table was not searched to the end.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SkipReason {
    /// It took longer than the time each table may take.
    TimedOut { seconds: u64 },
    /// Reading its columns or its rows failed (it was dropped, or the login may not read it).
    Failed { error: DriverError },
}

/// How a search ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchSummary {
    /// Tables searched to the end, with or without matches.
    pub searched: usize,
    /// Tables matched.
    pub matched: usize,
    /// Whether Stop ended it before the last table.
    pub stopped: bool,
}
