use std::io::Write;

use crate::domain::{Cell, ColumnMeta};

use super::ExportError;

/// Where an exporter writes: a file, or a buffer for the clipboard. `Send` because the Excel writer
/// needs it.
pub type ExportOutput = dyn Write + Send;

/// One export format, fed a result as it streams: `begin` once with the columns, `row` once per row in
/// order, then `finish` once. An exporter keeps only what its format needs between calls (column names, an
/// open `INSERT`), never the rows, so memory stays flat however long the result is.
///
/// A new format is a new file with one implementation, plus its arm in [`super::exporter_for`].
pub trait Exporter: Send {
    fn begin(&mut self, out: &mut ExportOutput, columns: &[ColumnMeta]) -> Result<(), ExportError>;

    /// `row` has one cell per column given to `begin`.
    fn row(&mut self, out: &mut ExportOutput, row: &[Cell]) -> Result<(), ExportError>;

    fn finish(&mut self, out: &mut ExportOutput) -> Result<(), ExportError>;
}
