use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::domain::{ColumnMeta, DriverError, Row};
use crate::drivers::{BatchSink, SinkFlow};

use super::{ExportError, ExportOutput, Exporter};

/// Progress goes out at most this often...
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);
/// ...or after this many new rows, whichever comes first.
const PROGRESS_ROWS: u64 = 1_000;

struct SinkState<'a> {
    exporter: &'a mut dyn Exporter,
    out: &'a mut ExportOutput,
    began: bool,
    rows_written: u64,
    /// The first write error; the driver only hears that the sink closed.
    error: Option<ExportError>,
    last_progress: Instant,
    last_progress_rows: u64,
}

/// A [`BatchSink`] that writes each batch through an exporter as it arrives, so a re-run streams straight
/// into the output and keeps no rows. A write error stops the driver (as a closed sink); `finish` returns
/// that error instead of the driver's.
///
/// The writes are synchronous inside the driver's task, like the decoding of the rows they follow: the
/// output is buffered (`BufWriter`), so a batch costs a memory copy and, now and then, one write to disk.
pub struct ExportSink<'a> {
    state: Mutex<SinkState<'a>>,
    progress: &'a (dyn Fn(u64) + Send + Sync),
}

impl<'a> ExportSink<'a> {
    pub fn new(
        exporter: &'a mut dyn Exporter,
        out: &'a mut ExportOutput,
        progress: &'a (dyn Fn(u64) + Send + Sync),
    ) -> Self {
        Self {
            state: Mutex::new(SinkState {
                exporter,
                out,
                began: false,
                rows_written: 0,
                error: None,
                last_progress: Instant::now(),
                last_progress_rows: 0,
            }),
            progress,
        }
    }

    /// The write error that stopped the export, if one did.
    pub fn take_error(&self) -> Option<ExportError> {
        self.lock().error.take()
    }

    /// Ends the export (a statement without columns gets an empty document) and returns the rows written.
    pub fn finish(self) -> Result<u64, ExportError> {
        let state = self
            .state
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(error) = state.error {
            return Err(error);
        }
        if !state.began {
            state.exporter.begin(state.out, &[])?;
        }
        state.exporter.finish(state.out)?;
        Ok(state.rows_written)
    }

    /// The state is plain data plus the exporter, which is only called while the lock is held.
    fn lock(&self) -> MutexGuard<'_, SinkState<'a>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl BatchSink for ExportSink<'_> {
    fn columns(&self, columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        let mut state = self.lock();
        let state = &mut *state;
        state.began = true;
        if let Err(error) = state.exporter.begin(state.out, &columns) {
            state.error = Some(error);
            return Err(DriverError::SinkClosed);
        }
        Ok(())
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        let report = {
            let mut guard = self.lock();
            let state = &mut *guard;
            for row in &rows {
                if let Err(error) = state.exporter.row(state.out, row) {
                    state.error = Some(error);
                    return Err(DriverError::SinkClosed);
                }
                state.rows_written += 1;
            }
            let due = state.rows_written - state.last_progress_rows >= PROGRESS_ROWS
                || state.last_progress.elapsed() >= PROGRESS_INTERVAL;
            due.then(|| {
                state.last_progress = Instant::now();
                state.last_progress_rows = state.rows_written;
                state.rows_written
            })
        };
        if let Some(rows_written) = report {
            (self.progress)(rows_written);
        }
        Ok(SinkFlow::Continue)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;
    use crate::domain::Cell;
    use crate::export::CsvExporter;
    use crate::export::samples::{columns, options};

    /// Fails every write, like a full disk.
    struct FullDisk;

    impl std::io::Write for FullDisk {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("no space left on device"))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn rows(from: i64, to: i64) -> Vec<Row> {
        (from..to).map(|id| vec![Cell::Int(id)]).collect()
    }

    #[test]
    fn batches_are_written_as_they_arrive() {
        let mut exporter = CsvExporter::new(&options());
        let mut out: Vec<u8> = Vec::new();
        let sink = ExportSink::new(&mut exporter, &mut out, &|_| {});

        sink.columns(columns(&["id"])).unwrap();
        sink.rows(rows(1, 3)).unwrap();
        sink.rows(rows(3, 4)).unwrap();
        let written = sink.finish().unwrap();

        assert_eq!(written, 3);
        assert_eq!(String::from_utf8(out).unwrap(), "id\r\n1\r\n2\r\n3\r\n");
    }

    #[test]
    fn progress_is_reported_every_thousand_rows() {
        let mut exporter = CsvExporter::new(&options());
        let mut out: Vec<u8> = Vec::new();
        let calls = AtomicU64::new(0);
        let last = AtomicU64::new(0);
        let progress = |written: u64| {
            calls.fetch_add(1, Ordering::SeqCst);
            last.store(written, Ordering::SeqCst);
        };
        let sink = ExportSink::new(&mut exporter, &mut out, &progress);

        sink.columns(columns(&["id"])).unwrap();
        sink.rows(rows(0, 600)).unwrap();
        sink.rows(rows(600, 1200)).unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(last.load(Ordering::SeqCst), 1200);
    }

    #[test]
    fn a_write_error_closes_the_sink_and_is_what_finish_returns() {
        let mut exporter = CsvExporter::new(&options());
        let mut out = FullDisk;
        let sink = ExportSink::new(&mut exporter, &mut out, &|_| {});

        let result = sink.columns(columns(&["id"]));

        assert_eq!(result, Err(DriverError::SinkClosed));
        assert!(matches!(
            sink.finish(),
            Err(ExportError::WriteFailed { message }) if message.contains("no space")
        ));
    }

    #[test]
    fn a_statement_without_columns_is_an_empty_document() {
        let mut exporter = crate::export::JsonExporter::new(&options());
        let mut out: Vec<u8> = Vec::new();
        let sink = ExportSink::new(&mut exporter, &mut out, &|_| {});

        assert_eq!(sink.finish().unwrap(), 0);
        assert_eq!(String::from_utf8(out).unwrap(), "[]\n");
    }
}
