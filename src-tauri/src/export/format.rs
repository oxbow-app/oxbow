use serde::{Deserialize, Serialize};

/// The file formats a result can be exported to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    /// RFC 4180: CRLF line ends, fields quoted when they need it.
    Csv,
    /// Tab-separated, LF line ends, quoted like CSV when a field holds a tab, a newline or a quote.
    Tsv,
    /// One pretty-printed array of objects.
    Json,
    /// One compact object per line.
    JsonLines,
    /// Multi-row `INSERT` statements, 100 rows each.
    Sql,
    /// A GitHub-flavored Markdown table.
    Markdown,
    /// A minimal HTML document holding one table.
    Html,
    /// `<rows><row><field name="...">` elements.
    Xml,
    /// An Excel workbook with one sheet.
    Xlsx,
}

impl ExportFormat {
    /// Whether the output is UTF-8 text, so it can go to the clipboard.
    pub fn is_text(self) -> bool {
        self != Self::Xlsx
    }
}
