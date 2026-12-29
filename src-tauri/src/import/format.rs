use std::path::Path;

use serde::{Deserialize, Serialize};

/// The file formats Oxbow imports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportFormat {
    /// Comma-separated by default; the separator is detected or chosen.
    Csv,
    /// Tab-separated, quoted like CSV.
    Tsv,
    /// A workbook: `.xlsx`, `.xlsm`, `.xlsb`, `.xls` or `.ods`, one sheet at a time.
    Excel,
    /// An array of objects, or one object per line (JSON Lines).
    Json,
}

impl ImportFormat {
    /// The format a file's extension stands for, or `None` for any other extension.
    pub fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "csv" => Some(Self::Csv),
            "tsv" | "tab" => Some(Self::Tsv),
            "xlsx" | "xlsm" | "xlsb" | "xls" | "ods" => Some(Self::Excel),
            "json" | "jsonl" | "ndjson" => Some(Self::Json),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extension_picks_the_format_in_any_case() {
        let format = |name: &str| ImportFormat::from_path(Path::new(name));

        assert_eq!(format("people.csv"), Some(ImportFormat::Csv));
        assert_eq!(format("people.TSV"), Some(ImportFormat::Tsv));
        assert_eq!(format("book.xlsx"), Some(ImportFormat::Excel));
        assert_eq!(format("book.ods"), Some(ImportFormat::Excel));
        assert_eq!(format("events.jsonl"), Some(ImportFormat::Json));
        assert_eq!(format("notes.txt"), None);
        assert_eq!(format("no_extension"), None);
    }
}
