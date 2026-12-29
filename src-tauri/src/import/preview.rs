use std::path::Path;

use serde::Serialize;

use crate::domain::{Cell, EngineKind};

use super::{
    ColumnProfile, ImportError, ImportFormat, ImportOptions, Separator, TextEncoding, ValueKind,
    open_file,
};
use crate::dialects::engine_dialect;

/// How many rows the preview shows.
pub const PREVIEW_ROWS: usize = 50;
/// How many rows the suggested types are inferred from.
pub const SAMPLE_ROWS: u64 = 1000;

/// A first look at a file: how it was read, its columns with a suggested type each, and its first rows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub format: ImportFormat,
    /// CSV and TSV: the separator in use, detected unless the options gave one.
    pub separator: Option<Separator>,
    /// CSV and TSV: the encoding in use, detected unless the options gave one.
    pub encoding: Option<TextEncoding>,
    /// Excel: every sheet, and the one shown.
    pub sheets: Vec<String>,
    pub sheet: Option<String>,
    pub columns: Vec<PreviewColumn>,
    /// The types a new table's column can be given, as `engine` names them, to pick from.
    pub type_choices: Vec<String>,
    /// The first [`PREVIEW_ROWS`] rows, one cell per column.
    pub rows: Vec<Vec<Cell>>,
    /// How many rows the types were inferred from: all of them, unless `more_rows`.
    pub sampled_rows: u64,
    /// The file has more rows than were sampled.
    pub more_rows: bool,
}

/// One file column and the type a new table would give it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewColumn {
    pub name: String,
    pub kind: ValueKind,
    /// The kind as `engine` names it (`bigint`, `decimal(6,2)`), for a new table.
    pub suggested_type: String,
}

/// Reads the first rows of `path` as `options` say. Blocking file I/O: call it from `spawn_blocking`.
pub fn preview_file(
    path: &Path,
    options: &ImportOptions,
    engine: EngineKind,
) -> Result<ImportPreview, ImportError> {
    let mut file = open_file(path, options)?;
    let columns = file.reader.columns().to_vec();
    let mut profiles = vec![ColumnProfile::default(); columns.len()];
    let mut rows = Vec::new();
    let mut sampled_rows = 0;
    while sampled_rows < SAMPLE_ROWS {
        let Some(row) = file.reader.next_row()? else {
            break;
        };
        for (profile, cell) in profiles.iter_mut().zip(&row) {
            profile.observe(cell);
        }
        if rows.len() < PREVIEW_ROWS {
            rows.push(row);
        }
        sampled_rows += 1;
    }
    let more_rows = sampled_rows == SAMPLE_ROWS && file.reader.next_row()?.is_some();

    let dialect = engine_dialect(engine).import;
    let columns = columns
        .into_iter()
        .zip(&profiles)
        .map(|(name, profile)| PreviewColumn {
            name,
            kind: profile.kind(),
            suggested_type: dialect.column_type(profile),
        })
        .collect();
    Ok(ImportPreview {
        format: file.format,
        separator: file.separator,
        encoding: file.encoding,
        sheets: file.sheets,
        sheet: file.sheet,
        columns,
        type_choices: dialect
            .type_choices()
            .iter()
            .map(|&name| name.to_owned())
            .collect(),
        rows,
        sampled_rows,
        more_rows,
    })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};
    use tempfile::{Builder, NamedTempFile};

    use super::*;

    fn file_named(suffix: &str, contents: &[u8]) -> NamedTempFile {
        let mut file = Builder::new().suffix(suffix).tempfile().unwrap();
        file.write_all(contents).unwrap();
        file
    }

    fn kinds(preview: &ImportPreview) -> Vec<(&str, ValueKind, &str)> {
        preview
            .columns
            .iter()
            .map(|column| {
                (
                    column.name.as_str(),
                    column.kind,
                    column.suggested_type.as_str(),
                )
            })
            .collect()
    }

    #[test]
    fn a_csv_preview_suggests_a_type_per_column() {
        let file = file_named(
            ".csv",
            b"id;price;born;name\n1;19,5;2026-10-21;Ada\n2;3;1990-01-01;\n",
        );

        let preview =
            preview_file(file.path(), &ImportOptions::default(), EngineKind::Postgres).unwrap();

        assert_eq!(preview.format, ImportFormat::Csv);
        assert_eq!(preview.separator, Some(Separator::Semicolon));
        // A decimal comma is not a number: it stays text, and the user decides.
        assert_eq!(
            kinds(&preview),
            vec![
                ("id", ValueKind::Integer, "integer"),
                ("price", ValueKind::Text, "text"),
                ("born", ValueKind::Date, "date"),
                ("name", ValueKind::Text, "text"),
            ]
        );
        assert_eq!(preview.rows.len(), 2);
        assert_eq!(preview.rows[1][3], Cell::Null);
        assert_eq!(preview.sampled_rows, 2);
        assert!(!preview.more_rows);
    }

    #[test]
    fn a_long_file_is_sampled_and_says_it_has_more() {
        let mut contents = String::from("n\n");
        for n in 0..SAMPLE_ROWS + 5 {
            contents.push_str(&format!("{n}\n"));
        }
        let file = file_named(".csv", contents.as_bytes());

        let preview =
            preview_file(file.path(), &ImportOptions::default(), EngineKind::MySql).unwrap();

        assert_eq!(preview.rows.len(), PREVIEW_ROWS);
        assert_eq!(preview.sampled_rows, SAMPLE_ROWS);
        assert!(preview.more_rows);
    }

    #[test]
    fn a_tsv_is_split_on_tabs() {
        let file = file_named(".tsv", b"a,b\tc\n1,2\t3\n");

        let preview =
            preview_file(file.path(), &ImportOptions::default(), EngineKind::Postgres).unwrap();

        assert_eq!(preview.separator, Some(Separator::Tab));
        assert_eq!(preview.columns.len(), 2);
    }

    #[test]
    fn an_unknown_extension_needs_a_format() {
        let file = file_named(".txt", b"a\n1\n");

        let error =
            preview_file(file.path(), &ImportOptions::default(), EngineKind::Postgres).unwrap_err();
        assert_eq!(error, ImportError::UnknownImportFormat);

        let options = ImportOptions {
            format: Some(ImportFormat::Csv),
            ..ImportOptions::default()
        };
        assert!(preview_file(file.path(), &options, EngineKind::Postgres).is_ok());
    }

    fn workbook() -> NamedTempFile {
        let file = Builder::new().suffix(".xlsx").tempfile().unwrap();
        let mut workbook = Workbook::new();
        let date = Format::new().set_num_format("yyyy-mm-dd");
        let sheet = workbook.add_worksheet().set_name("People").unwrap();
        sheet.write(0, 0, "id").unwrap();
        sheet.write(0, 1, "name").unwrap();
        sheet.write(0, 2, "joined").unwrap();
        sheet.write(0, 3, "score").unwrap();
        sheet.write(1, 0, 1).unwrap();
        sheet.write(1, 1, "Ada").unwrap();
        let joined = ExcelDateTime::from_ymd(2026, 10, 21).unwrap();
        sheet.write_with_format(1, 2, &joined, &date).unwrap();
        sheet.write(1, 3, 9.5).unwrap();
        sheet.write(3, 0, 2).unwrap();
        workbook.add_worksheet().set_name("Empty").unwrap();
        workbook.save(file.path()).unwrap();
        file
    }

    #[test]
    fn an_excel_preview_keeps_cell_types_and_lists_the_sheets() {
        let file = workbook();

        let preview =
            preview_file(file.path(), &ImportOptions::default(), EngineKind::Postgres).unwrap();

        assert_eq!(preview.format, ImportFormat::Excel);
        assert_eq!(preview.sheets, vec!["People", "Empty"]);
        assert_eq!(preview.sheet.as_deref(), Some("People"));
        assert_eq!(
            kinds(&preview),
            vec![
                ("id", ValueKind::Integer, "integer"),
                ("name", ValueKind::Text, "text"),
                ("joined", ValueKind::Date, "date"),
                ("score", ValueKind::Float, "double precision"),
            ]
        );
        // The blank sheet row between the two is skipped.
        assert_eq!(
            preview.rows,
            vec![
                vec![
                    Cell::Int(1),
                    Cell::Text("Ada".into()),
                    Cell::Date("2026-10-21".into()),
                    Cell::Float(9.5)
                ],
                vec![Cell::Int(2), Cell::Null, Cell::Null, Cell::Null],
            ]
        );
    }

    #[test]
    fn an_excel_sheet_is_chosen_by_name() {
        let file = workbook();
        let empty = ImportOptions {
            sheet: Some("Empty".into()),
            ..ImportOptions::default()
        };
        let missing = ImportOptions {
            sheet: Some("Gone".into()),
            ..ImportOptions::default()
        };

        assert_eq!(
            preview_file(file.path(), &empty, EngineKind::Postgres).unwrap_err(),
            ImportError::NoFileColumns
        );
        assert_eq!(
            preview_file(file.path(), &missing, EngineKind::Postgres).unwrap_err(),
            ImportError::SheetNotFound {
                sheet: "Gone".into()
            }
        );
    }

    #[test]
    fn a_json_preview_reads_typed_values() {
        let file = file_named(".json", br#"[{"id": 1, "ok": true, "meta": {"a": 1}}]"#);

        let preview =
            preview_file(file.path(), &ImportOptions::default(), EngineKind::MySql).unwrap();

        assert_eq!(
            kinds(&preview),
            vec![
                ("id", ValueKind::Integer, "int"),
                ("ok", ValueKind::Boolean, "boolean"),
                ("meta", ValueKind::Json, "json"),
            ]
        );
    }

    #[test]
    fn a_missing_file_is_unreadable() {
        let error = preview_file(
            Path::new("/nonexistent/oxbow/file.csv"),
            &ImportOptions::default(),
            EngineKind::Postgres,
        )
        .unwrap_err();

        assert!(matches!(error, ImportError::FileUnreadable { .. }));
    }
}
