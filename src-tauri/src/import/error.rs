use serde::Serialize;

/// Why a file could not be read for an import. Rows are counted from 1 and without the header row, as the
/// preview numbers them. Every `kind` is unique across all command errors, so the frontend switches on `kind`
/// alone.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ImportError {
    /// The file could not be opened or read (moved, deleted, no permission).
    #[error("the file could not be read: {message}")]
    FileUnreadable { message: String },
    /// The extension is none of the formats Oxbow imports, and no format was given.
    #[error("the file is not CSV, TSV, Excel or JSON")]
    UnknownImportFormat,
    /// A CSV or TSV row is not valid UTF-8 text.
    #[error("row {row} is not UTF-8 text")]
    NotUtf8 { row: u64 },
    /// A CSV or TSV row could not be parsed (an unclosed quote, for example).
    #[error("row {row} could not be read: {message}")]
    MalformedRow { row: u64, message: String },
    /// A row has a different number of values than the first row.
    #[error("row {row} has {found} values instead of {expected}")]
    WrongValueCount {
        row: u64,
        expected: usize,
        found: usize,
    },
    /// The spreadsheet could not be opened (damaged, password-protected, or not really a spreadsheet).
    #[error("the spreadsheet could not be opened: {message}")]
    SpreadsheetUnreadable { message: String },
    /// The chosen sheet is not in the workbook.
    #[error("the workbook has no sheet named {sheet}")]
    SheetNotFound { sheet: String },
    /// A spreadsheet cell holds an error value (`#DIV/0!`, `#N/A`).
    #[error("row {row}, column {column} holds the error {error}")]
    CellError {
        row: u64,
        column: String,
        error: String,
    },
    /// The JSON is not valid, or not an array of objects or one object per line.
    #[error("the JSON could not be read: {message}")]
    InvalidJson { message: String },
    /// A JSON row is not an object, so it has no column names.
    #[error("row {row} is not a JSON object")]
    NotAnObject { row: u64 },
    /// The file has no columns: it is empty, or its sheet is.
    #[error("the file has no columns")]
    NoFileColumns,
}

impl From<std::io::Error> for ImportError {
    fn from(error: std::io::Error) -> Self {
        Self::FileUnreadable {
            message: error.to_string(),
        }
    }
}
