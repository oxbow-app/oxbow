//! Exporting result rows to files and to the clipboard. Each format is one [`Exporter`] in its own file,
//! fed the columns and then the rows one by one, writing to any `Write`; [`ExportSink`] connects an exporter
//! to a running statement so a re-run streams straight into the file. No I/O besides the given writer, and
//! no driver types.
//!
//! How each format spells a value is documented on its exporter; the shared text rules are in `value.rs`
//! and the JSON rules in `json_value.rs`.

mod atomic_file;
pub mod commands;
mod csv;
mod delimited;
mod error;
mod exporter;
mod format;
mod html;
mod json;
mod json_lines;
mod json_value;
mod markdown;
mod options;
pub mod service;
mod sink;
mod sql_insert;
mod tsv;
mod value;
mod xlsx;
mod xml;

#[cfg(test)]
mod samples;

use crate::domain::EngineKind;

pub use atomic_file::AtomicFile;
pub use csv::CsvExporter;
pub use error::ExportError;
pub use exporter::{ExportOutput, Exporter};
pub use format::ExportFormat;
pub use html::HtmlExporter;
pub use json::JsonExporter;
pub use json_lines::JsonLinesExporter;
pub use markdown::MarkdownExporter;
pub use options::{CsvDelimiter, ExportOptions};
pub use service::{ExportServiceError, ExportSource, ResultScope};
pub use sink::ExportSink;
pub use sql_insert::{ROWS_PER_INSERT, SqlInsertExporter, sql_literal};
pub use tsv::TsvExporter;
pub use value::cell_text;
pub use xlsx::XlsxExporter;
pub use xml::XmlExporter;

/// The exporter for a format; the only place that matches on [`ExportFormat`]. `engine` sets the SQL
/// dialect of the INSERT export.
pub fn exporter_for(
    format: ExportFormat,
    options: &ExportOptions,
    engine: EngineKind,
) -> Result<Box<dyn Exporter>, ExportError> {
    let exporter: Box<dyn Exporter> = match format {
        ExportFormat::Csv => Box::new(CsvExporter::new(options)),
        ExportFormat::Tsv => Box::new(TsvExporter::new(options)),
        ExportFormat::Json => Box::new(JsonExporter::new(options)),
        ExportFormat::JsonLines => Box::new(JsonLinesExporter::new(options)),
        ExportFormat::Sql => Box::new(SqlInsertExporter::new(options, engine)?),
        ExportFormat::Markdown => Box::new(MarkdownExporter::new(options)),
        ExportFormat::Html => Box::new(HtmlExporter::new(options)),
        ExportFormat::Xml => Box::new(XmlExporter::new(options)),
        ExportFormat::Xlsx => Box::new(XlsxExporter::new(options)),
    };
    Ok(exporter)
}
