use serde::{Deserialize, Serialize};

use super::ImportFormat;

/// The field separator of a CSV file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Separator {
    Comma,
    Semicolon,
    Tab,
    Pipe,
}

impl Separator {
    pub const ALL: [Separator; 4] = [Self::Comma, Self::Semicolon, Self::Tab, Self::Pipe];

    pub fn as_byte(self) -> u8 {
        match self {
            Self::Comma => b',',
            Self::Semicolon => b';',
            Self::Tab => b'\t',
            Self::Pipe => b'|',
        }
    }
}

/// The text encoding of a CSV or TSV file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextEncoding {
    Utf8,
    /// Little-endian unless a byte order mark says otherwise: Excel's "Unicode Text" on Windows.
    Utf16,
    /// Windows' Western code page, a superset of Latin-1: what older Windows programs and Excel's plain
    /// "CSV" write.
    Windows1252,
}

/// How to read the file. Every field has a default, so the frontend sends only what the user changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportOptions {
    /// `None` takes the format from the file's extension.
    pub format: Option<ImportFormat>,
    /// CSV only; `None` detects it from the first lines. TSV is always a tab.
    pub separator: Option<Separator>,
    /// CSV and TSV; `None` detects it from the start of the file.
    pub encoding: Option<TextEncoding>,
    /// CSV, TSV and Excel: the first row holds the column names. Without it the columns are `column_1`,
    /// `column_2`… JSON takes the names from the object keys.
    pub header_row: bool,
    /// Excel only; `None` is the first sheet.
    pub sheet: Option<String>,
    /// An empty value is SQL `NULL` instead of an empty string. Empty spreadsheet cells and JSON `null`
    /// are always `NULL`.
    pub empty_as_null: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            format: None,
            separator: None,
            encoding: None,
            header_row: true,
            sheet: None,
            empty_as_null: true,
        }
    }
}
