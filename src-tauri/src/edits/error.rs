use serde::Serialize;

/// Why a set of pending changes could not be turned into SQL.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EditError {
    /// An update or delete has no key columns, so it could not target a single row.
    #[error("an update or delete needs the primary key columns to identify the row")]
    MissingKey,
    /// A key column holds NULL; `= NULL` never matches a row.
    #[error("the key column `{column}` is NULL, so the row cannot be identified")]
    NullKey { column: String },
    /// An update that sets no columns.
    #[error("an update must change at least one column")]
    EmptySet,
}
