//! Reading files to import into a table: CSV, TSV, Excel workbooks and JSON. Each format is a
//! [`RowReader`] in its own file that gives the column names and then the rows as `Cell`s; the preview
//! shows the first rows and suggests a column type for a new table, and [`insert_rows`] builds the
//! `INSERT`s. No I/O besides reading the file, and no driver types: running the statements is
//! `import::service`'s.

pub mod commands;
mod decoding_reader;
mod delimited;
mod dialect;
mod error;
mod format;
mod inference;
mod insert;
mod json;
mod options;
mod preview;
mod reader;
mod service;
mod spreadsheet;
mod target;

pub use dialect::{ImportDialect, MYSQL_IMPORT, POSTGRES_IMPORT, SQLITE_IMPORT};
pub use error::ImportError;
pub use format::ImportFormat;
pub use inference::{ColumnProfile, ValueKind};
pub use insert::{MAX_ROWS_PER_INSERT, insert_rows, rows_per_insert};
pub use options::{ImportOptions, Separator, TextEncoding};
pub use preview::{ImportPreview, PREVIEW_ROWS, PreviewColumn, SAMPLE_ROWS, preview_file};
pub use reader::{OpenedFile, RowReader, open_file};
pub use service::{ImportServiceError, ImportSummary, RunningImport, RunningImports, import_rows};
pub use target::{ColumnMapping, ImportTarget, NewTableColumn};
