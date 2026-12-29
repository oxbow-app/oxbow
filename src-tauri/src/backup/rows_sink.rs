use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::domain::{Cell, ColumnMeta, DriverError, Row};
use crate::drivers::{BatchSink, SinkFlow};

use super::{BackupError, BackupFile};

/// How much SQL one `INSERT` holds before the next one starts: large enough that a restore is not one
/// round trip per row, small enough for any server's packet limit and for a reader that takes the file
/// statement by statement.
const INSERT_BYTES: usize = 512 * 1024;

/// Progress goes out at most this often.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

struct SinkState<'a> {
    file: &'a mut BackupFile,
    /// Bytes of the `INSERT` being written; 0 when none is open.
    open_bytes: usize,
    rows: u64,
    /// The first error; the driver only hears that the sink closed.
    error: Option<BackupError>,
    last_progress: Instant,
}

/// A [`BatchSink`] that writes a table's rows into a backup file as multi-row `INSERT`s while they arrive,
/// so no table is ever held in memory. Each cell is already an SQL literal (see
/// `BackupTable::select`).
pub struct RowsSink<'a> {
    table: &'a str,
    insert: &'a str,
    state: Mutex<SinkState<'a>>,
    cancelled: &'a AtomicBool,
    progress: &'a (dyn Fn(u64) + Send + Sync),
}

impl<'a> RowsSink<'a> {
    /// `insert` is the statement's head up to `VALUES`; `progress` hears the table's rows written so far.
    pub fn new(
        file: &'a mut BackupFile,
        table: &'a str,
        insert: &'a str,
        cancelled: &'a AtomicBool,
        progress: &'a (dyn Fn(u64) + Send + Sync),
    ) -> Self {
        Self {
            table,
            insert,
            state: Mutex::new(SinkState {
                file,
                open_bytes: 0,
                rows: 0,
                error: None,
                last_progress: Instant::now(),
            }),
            cancelled,
            progress,
        }
    }

    /// Ends the last `INSERT` and returns the rows written, or the error that stopped the table.
    pub fn finish(self) -> Result<u64, BackupError> {
        let state = self
            .state
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(error) = state.error {
            return Err(error);
        }
        if state.open_bytes > 0 {
            state.file.write(";\n")?;
        }
        Ok(state.rows)
    }

    fn lock(&self) -> MutexGuard<'_, SinkState<'a>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write_row(&self, state: &mut SinkState<'a>, row: &Row) -> Result<(), BackupError> {
        let mut values = String::from("(");
        for (index, cell) in row.iter().enumerate() {
            if index > 0 {
                values.push_str(", ");
            }
            let Some(literal) = literal(cell) else {
                return Err(BackupError::BackupUnreadableRows {
                    table: self.table.to_owned(),
                });
            };
            values.push_str(&literal);
        }
        values.push(')');

        if state.open_bytes > 0 && state.open_bytes + values.len() > INSERT_BYTES {
            state.file.write(";\n")?;
            state.open_bytes = 0;
        }
        let mut text = String::with_capacity(values.len() + self.insert.len() + 2);
        if state.open_bytes == 0 {
            let _ = writeln!(text, "{}", self.insert);
        } else {
            text.push_str(",\n");
        }
        text.push_str(&values);
        state.open_bytes += text.len();
        state.rows += 1;
        state.file.write(&text)
    }
}

/// The literal a cell carries. The plan's `SELECT`s return text, which is what every driver hands over
/// for a text column; a driver that hands the same characters over as bytes or as a number is read too.
fn literal(cell: &Cell) -> Option<std::borrow::Cow<'_, str>> {
    use std::borrow::Cow;
    match cell {
        Cell::Text(text)
        | Cell::Decimal(text)
        | Cell::Json(text)
        | Cell::Uuid(text)
        | Cell::Date(text)
        | Cell::Time(text)
        | Cell::Timestamp(text)
        | Cell::TimestampTz(text)
        | Cell::Other { text, .. } => Some(Cow::Borrowed(text)),
        Cell::Bytes(bytes) => std::str::from_utf8(bytes).ok().map(Cow::Borrowed),
        Cell::Int(number) => Some(Cow::Owned(number.to_string())),
        Cell::Null => Some(Cow::Borrowed("NULL")),
        Cell::Bool(_) | Cell::Float(_) | Cell::Array(_) => None,
    }
}

impl BatchSink for RowsSink<'_> {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        if self.cancelled.load(Ordering::SeqCst) {
            return Ok(SinkFlow::Stop);
        }
        let report = {
            let mut guard = self.lock();
            let state = &mut *guard;
            for row in &rows {
                if let Err(error) = self.write_row(state, row) {
                    state.error = Some(error);
                    return Err(DriverError::SinkClosed);
                }
            }
            (state.last_progress.elapsed() >= PROGRESS_INTERVAL).then(|| {
                state.last_progress = Instant::now();
                state.rows
            })
        };
        if let Some(rows) = report {
            (self.progress)(rows);
        }
        Ok(SinkFlow::Continue)
    }
}
