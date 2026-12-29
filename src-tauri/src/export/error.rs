use serde::Serialize;

use super::ExportFormat;

/// Why an export could not be written. Every `kind` is unique across all command errors, so the frontend
/// switches on `kind` alone.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ExportError {
    /// The output could not be written (disk full, no permission, the folder is gone).
    #[error("the export could not be written: {message}")]
    WriteFailed { message: String },
    /// The format holds fewer rows than the result has (Excel: 1,048,576 rows per sheet, header included).
    #[error("{format:?} holds at most {limit} rows")]
    TooManyRows { format: ExportFormat, limit: u64 },
    /// A binary format (Excel) asked for as text, for the clipboard.
    #[error("{format:?} is not a text format")]
    NotText { format: ExportFormat },
    /// The clipboard only takes rows already in memory; running the query again is for files.
    #[error("copying needs rows that are already loaded")]
    NeedsLoadedRows,
    /// A selection named a row the result does not have.
    #[error("row {index} is not in the result")]
    RowOutOfRange { index: u64 },
    /// A selection named a column the result does not have.
    #[error("column {index} is not in the result")]
    ColumnOutOfRange { index: u64 },
    /// SQL INSERT export without a target table name.
    #[error("the target table name is empty")]
    EmptyTableName,
}

impl From<std::io::Error> for ExportError {
    fn from(error: std::io::Error) -> Self {
        Self::WriteFailed {
            message: error.to_string(),
        }
    }
}
