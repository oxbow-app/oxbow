use serde::Serialize;

use crate::sql::ConditionIssue;

/// Why a schema change could not be turned into DDL. Nothing was sent to the server.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum DdlError {
    /// A table, column, key or index name is empty.
    #[error("a name is empty")]
    EmptyName,
    /// A new table has no columns.
    #[error("table {table} needs at least one column")]
    NoColumns { table: String },
    /// A foreign key or index lists no columns, or a foreign key pairs a different number of columns.
    #[error("the columns of {name} do not pair up")]
    ColumnsMismatch { name: String },
    /// The type of `column` is empty, or is not a single fragment of SQL.
    #[error("the type of column {column} is not valid: {reason}")]
    InvalidType { column: String, reason: String },
    /// The default of `column` is not a single fragment of SQL.
    #[error("the default of column {column} is not valid: {reason}")]
    InvalidDefault { column: String, reason: String },
    /// An `AlterColumn` whose `before` and `after` name different columns.
    #[error("column {column} cannot be renamed by an alter; rename it on its own")]
    RenameInAlter { column: String },
}

impl DdlError {
    pub(super) fn invalid_type(column: &str, issue: ConditionIssue) -> Self {
        Self::InvalidType {
            column: column.to_owned(),
            reason: reason(issue).to_owned(),
        }
    }

    pub(super) fn invalid_default(column: &str, issue: ConditionIssue) -> Self {
        Self::InvalidDefault {
            column: column.to_owned(),
            reason: reason(issue).to_owned(),
        }
    }
}

/// Why a type or default cannot sit inside the statement, in words that fit them (the issues are worded
/// for a table filter).
fn reason(issue: ConditionIssue) -> &'static str {
    match issue {
        ConditionIssue::Semicolon => "it cannot contain `;`",
        ConditionIssue::Unterminated => "a string, quoted name or comment in it is never closed",
        ConditionIssue::UnbalancedParentheses => "its parentheses are not balanced",
        ConditionIssue::ExecutableComment | ConditionIssue::Comment => {
            "it cannot contain a comment"
        }
    }
}

/// Change `index` of a batch (counting from 0) could not be turned into DDL.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("schema change {index} is invalid: {error}")]
pub struct InvalidSchemaChange {
    pub index: usize,
    pub error: DdlError,
}
