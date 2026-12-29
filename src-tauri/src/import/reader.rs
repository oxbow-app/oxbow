use std::collections::HashSet;
use std::path::Path;

use crate::domain::Cell;

use super::{
    ImportError, ImportFormat, ImportOptions, Separator, TextEncoding, delimited, json, spreadsheet,
};

/// A file being read, one row at a time.
pub trait RowReader: Send {
    /// The column names, unique and never empty (see [`column_names`]).
    fn columns(&self) -> &[String];

    /// The next row, one cell per column, or `None` after the last one. Blank rows are skipped.
    fn next_row(&mut self) -> Result<Option<Vec<Cell>>, ImportError>;
}

/// A file opened for import: its reader and what was found or chosen while opening it.
pub struct OpenedFile {
    pub format: ImportFormat,
    /// CSV and TSV: the separator in use, detected when the options left it out.
    pub separator: Option<Separator>,
    /// CSV and TSV: the encoding in use, detected when the options left it out.
    pub encoding: Option<TextEncoding>,
    /// Excel: every sheet of the workbook, and the one being read.
    pub sheets: Vec<String>,
    pub sheet: Option<String>,
    pub reader: Box<dyn RowReader>,
}

/// Opens `path` with the reader of its format: the one in `options`, or the one its extension stands for.
pub fn open_file(path: &Path, options: &ImportOptions) -> Result<OpenedFile, ImportError> {
    let format = options
        .format
        .or_else(|| ImportFormat::from_path(path))
        .ok_or(ImportError::UnknownImportFormat)?;
    match format {
        ImportFormat::Csv | ImportFormat::Tsv => {
            let separator = match format {
                ImportFormat::Tsv => Some(Separator::Tab),
                _ => options.separator,
            };
            let opened = delimited::open(path, separator, options)?;
            Ok(OpenedFile {
                format,
                separator: Some(opened.separator),
                encoding: Some(opened.encoding),
                sheets: Vec::new(),
                sheet: None,
                reader: Box::new(opened.reader),
            })
        }
        ImportFormat::Excel => {
            let (reader, sheets, sheet) = spreadsheet::open(path, options)?;
            Ok(OpenedFile {
                format,
                separator: None,
                encoding: None,
                sheets,
                sheet: Some(sheet),
                reader: Box::new(reader),
            })
        }
        ImportFormat::Json => Ok(OpenedFile {
            format,
            separator: None,
            encoding: None,
            sheets: Vec::new(),
            sheet: None,
            reader: Box::new(json::open(path, options)?),
        }),
    }
}

/// Column names a table can take from a header: trimmed, `column_N` for an empty one (N counts from 1),
/// and `name_2`, `name_3`… for a repeated one, so every file column can be told apart.
pub fn column_names(header: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut taken = HashSet::new();
    header
        .into_iter()
        .enumerate()
        .map(|(index, raw)| {
            let trimmed = raw.trim();
            let base = if trimmed.is_empty() {
                format!("column_{}", index + 1)
            } else {
                trimmed.to_owned()
            };
            let mut name = base.clone();
            let mut suffix = 2;
            while !taken.insert(name.to_lowercase()) {
                name = format!("{base}_{suffix}");
                suffix += 1;
            }
            name
        })
        .collect()
}

/// Names for a file read without a header row: `column_1`, `column_2`…
pub fn numbered_columns(count: usize) -> Vec<String> {
    (1..=count).map(|n| format!("column_{n}")).collect()
}

/// A text value as a cell: `NULL` when it is empty and the options say so.
pub fn text_cell(text: String, options: &ImportOptions) -> Cell {
    if text.is_empty() && options.empty_as_null {
        return Cell::Null;
    }
    Cell::Text(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(header: &[&str]) -> Vec<String> {
        column_names(header.iter().map(|name| (*name).to_owned()))
    }

    #[test]
    fn header_names_are_trimmed() {
        assert_eq!(names(&[" id ", "name"]), vec!["id", "name"]);
    }

    #[test]
    fn an_empty_header_is_numbered_by_its_position() {
        assert_eq!(names(&["id", "", "  "]), vec!["id", "column_2", "column_3"]);
    }

    #[test]
    fn a_repeated_header_gets_a_suffix_ignoring_case() {
        assert_eq!(
            names(&["name", "Name", "name", "name_2"]),
            vec!["name", "Name_2", "name_3", "name_2_2"]
        );
    }

    #[test]
    fn empty_text_is_null_only_when_asked() {
        let mut options = ImportOptions::default();
        assert_eq!(text_cell(String::new(), &options), Cell::Null);

        options.empty_as_null = false;
        assert_eq!(
            text_cell(String::new(), &options),
            Cell::Text(String::new())
        );
        assert_eq!(text_cell("a".into(), &options), Cell::Text("a".into()));
    }
}
