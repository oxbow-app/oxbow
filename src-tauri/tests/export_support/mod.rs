//! Shared by the export integration tests: exporting a table to a file in every format, and reading CSV,
//! JSON and Excel files back.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use oxbow_lib::domain::{EngineKind, Row, TableView};
use oxbow_lib::drivers::Session;
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::edits::TableRef;
use oxbow_lib::export::service::{export_query, export_table};
use oxbow_lib::export::{AtomicFile, ExportFormat, ExportOptions, exporter_for};
use oxbow_lib::sessions::TableTarget;

pub const FORMATS: [(ExportFormat, &str); 9] = [
    (ExportFormat::Csv, "csv"),
    (ExportFormat::Tsv, "tsv"),
    (ExportFormat::Json, "json"),
    (ExportFormat::JsonLines, "jsonl"),
    (ExportFormat::Sql, "sql"),
    (ExportFormat::Markdown, "md"),
    (ExportFormat::Html, "html"),
    (ExportFormat::Xml, "xml"),
    (ExportFormat::Xlsx, "xlsx"),
];

pub async fn run(session: &dyn Session, sql: &str) {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
}

/// Every row `sql` returns.
pub async fn rows(session: &dyn Session, sql: &str) -> Vec<Row> {
    let sink = RecordingSink::default();
    session
        .execute(sql, &[], &sink)
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
    sink.events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect()
}

/// Options whose SQL export targets `target` (so the statements can be run back into a copy).
pub fn options_targeting(schema: &str, target: &str) -> ExportOptions {
    ExportOptions {
        table: TableRef {
            schema: Some(schema.to_owned()),
            table: target.to_owned(),
        },
        ..ExportOptions::default()
    }
}

/// Exports `schema.table` to `<dir>/<table>.<ext>` and returns the path and the rows written.
#[expect(
    clippy::too_many_arguments,
    reason = "a test helper that mirrors the service call"
)]
pub async fn export_table_to_file(
    session: &dyn Session,
    engine: EngineKind,
    schema: &str,
    table: &str,
    format: ExportFormat,
    extension: &str,
    options: &ExportOptions,
    dir: &Path,
) -> (PathBuf, u64) {
    let path = dir.join(format!("{table}.{extension}"));
    let mut file = AtomicFile::create(&path).expect("the temp dir is writable");
    let mut exporter = exporter_for(format, options, engine).expect("the options are valid");
    let target = TableTarget {
        schema,
        table,
        view: &TableView::default(),
    };
    let written = export_table(
        session,
        engine,
        target,
        &mut *exporter,
        file.writer(),
        &|_| {},
    )
    .await
    .unwrap_or_else(|error| panic!("exporting {format:?} failed: {error:?}"));
    file.commit().expect("the export is moved into place");
    (path, written)
}

/// Runs `sql` and streams it to a CSV file, returning the path and the rows written.
pub async fn export_query_to_csv(session: &dyn Session, sql: &str, dir: &Path) -> (PathBuf, u64) {
    let path = dir.join("query.csv");
    let mut file = AtomicFile::create(&path).expect("the temp dir is writable");
    let options = ExportOptions::default();
    let mut exporter = exporter_for(ExportFormat::Csv, &options, EngineKind::Postgres).unwrap();
    let written = export_query(session, sql, &mut *exporter, file.writer(), &|_| {})
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
    file.commit().unwrap();
    (path, written)
}

/// One CSV field: its text and whether it was quoted (an empty quoted field is an empty string, an empty
/// unquoted one is NULL).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvField {
    pub text: String,
    pub quoted: bool,
}

/// Parses RFC 4180 CSV (CRLF records, quotes doubled inside quoted fields).
pub fn parse_csv(text: &str, delimiter: char) -> Vec<Vec<CsvField>> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = CsvField {
        text: String::new(),
        quoted: false,
    };
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.text.push('"');
                }
                '"' => in_quotes = false,
                c => field.text.push(c),
            }
            continue;
        }
        match c {
            '"' => {
                in_quotes = true;
                field.quoted = true;
            }
            '\r' if chars.peek() == Some(&'\n') => {
                chars.next();
                record.push(std::mem::replace(
                    &mut field,
                    CsvField {
                        text: String::new(),
                        quoted: false,
                    },
                ));
                records.push(std::mem::take(&mut record));
            }
            c if c == delimiter => record.push(std::mem::replace(
                &mut field,
                CsvField {
                    text: String::new(),
                    quoted: false,
                },
            )),
            c => field.text.push(c),
        }
    }
    records
}

/// The XML of the workbook's first sheet, read with Rust's `zip` crate on every platform.
pub fn sheet_xml(path: &Path) -> String {
    let file = File::open(path).expect("the workbook is readable");
    let mut archive = zip::ZipArchive::new(file).expect("the workbook is a ZIP archive");
    let mut sheet = archive
        .by_name("xl/worksheets/sheet1.xml")
        .expect("the workbook has a first sheet");
    let mut xml = String::new();
    sheet
        .read_to_string(&mut xml)
        .expect("the sheet is UTF-8 XML");
    xml
}

/// The cells of a constant-memory sheet as `(reference, value)`: inline strings and numbers, unescaped.
pub fn sheet_cells(xml: &str) -> Vec<(String, String)> {
    let mut cells = Vec::new();
    for part in xml.split("<c r=\"").skip(1) {
        let reference = part.split('"').next().unwrap_or_default().to_owned();
        let value = if let Some(text) = between(part, "<t>", "</t>")
            .or_else(|| between(part, "<t xml:space=\"preserve\">", "</t>"))
        {
            unescape(text)
        } else if let Some(number) = between(part, "<v>", "</v>") {
            number.to_owned()
        } else {
            String::new()
        };
        cells.push((reference, value));
    }
    cells
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let cell_end = text.find("</c>").unwrap_or(text.len());
    let text = &text[..cell_end];
    let from = text.find(start)? + start.len();
    let to = text[from..].find(end)? + from;
    Some(&text[from..to])
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("_x000D_", "\r")
        .replace("&amp;", "&")
}

/// The value of one cell by reference (`B2`).
pub fn cell<'a>(cells: &'a [(String, String)], reference: &str) -> Option<&'a str> {
    cells
        .iter()
        .find(|(r, _)| r == reference)
        .map(|(_, value)| value.as_str())
}
