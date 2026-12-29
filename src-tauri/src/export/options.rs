use serde::{Deserialize, Serialize};

use crate::edits::TableRef;

/// The field separator of a CSV export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CsvDelimiter {
    #[default]
    Comma,
    /// For spreadsheets in locales where the comma is the decimal separator.
    Semicolon,
}

impl CsvDelimiter {
    pub fn as_char(self) -> char {
        match self {
            Self::Comma => ',',
            Self::Semicolon => ';',
        }
    }
}

/// Options of every format; each format reads the ones that apply to it and ignores the rest. Every field
/// has a default, so the frontend sends only what the user changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportOptions {
    /// CSV only.
    pub delimiter: CsvDelimiter,
    /// CSV, TSV and Excel: write the column names as the first row. Markdown and HTML tables always have
    /// one.
    pub include_header: bool,
    /// CSV, TSV, Markdown, HTML and Excel: write NULL as the text `NULL` instead of an empty field. JSON, XML
    /// and SQL have a null of their own.
    pub null_as_text: bool,
    /// JSON and JSON Lines: write decimals as JSON numbers instead of strings. Off by default, because most
    /// JSON readers parse numbers into doubles and lose digits.
    pub decimals_as_numbers: bool,
    /// CSV and TSV saved to a file: start with a UTF-8 byte order mark, which Excel needs to read accents
    /// correctly. Never on the clipboard (`export_to_string` turns it off).
    pub byte_order_mark: bool,
    /// SQL only: the table the `INSERT` statements target.
    pub table: TableRef,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            delimiter: CsvDelimiter::Comma,
            include_header: true,
            null_as_text: false,
            decimals_as_numbers: false,
            byte_order_mark: false,
            table: TableRef {
                schema: None,
                table: "table_name".to_owned(),
            },
        }
    }
}
