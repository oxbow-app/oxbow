//! Running one agent read: in its own read-only transaction that is always rolled back, with a row cap and a
//! timeout. The caller holds the session exclusively and has already classified the statement as a read.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::domain::{ColumnMeta, DriverError, Row};
use crate::drivers::{BatchSink, Session, SinkFlow};

/// Both engines accept this form (PostgreSQL also takes `BEGIN READ ONLY`; MySQL only this one).
const BEGIN_READ_ONLY: &str = "START TRANSACTION READ ONLY";

#[derive(Debug, Default)]
pub struct ReadOutput {
    pub columns: Vec<ColumnMeta>,
    pub rows: Vec<Row>,
    /// More rows existed past the cap; the statement was stopped on the server.
    pub truncated: bool,
}

/// Runs `sql` between `START TRANSACTION READ ONLY` and `ROLLBACK`, keeping at most `max_rows` rows.
pub async fn run_read_only(
    session: &dyn Session,
    sql: &str,
    max_rows: usize,
    timeout: Duration,
) -> Result<ReadOutput, DriverError> {
    session.execute(BEGIN_READ_ONLY, &[], &Discard).await?;
    let sink = CappedSink::new(max_rows);
    let outcome = session
        .execute_with_timeout(sql, &[], &sink, Some(timeout))
        .await;
    // The rollback runs whatever happened: a read-only transaction holds nothing worth keeping, and leaving it
    // open would make the next call fail or see an old snapshot.
    let rollback = session.execute("ROLLBACK", &[], &Discard).await;
    outcome?;
    if let Err(error) = rollback {
        log::error!("ROLLBACK after an MCP read failed: {error}");
    }
    Ok(sink.into_output())
}

/// Keeps the first `max_rows` rows and asks the driver to stop at the first row past them.
struct CappedSink {
    max_rows: usize,
    output: Mutex<ReadOutput>,
}

impl CappedSink {
    fn new(max_rows: usize) -> Self {
        Self {
            max_rows,
            output: Mutex::new(ReadOutput::default()),
        }
    }

    fn into_output(self) -> ReadOutput {
        self.output
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl BatchSink for CappedSink {
    fn columns(&self, columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        self.output
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .columns = columns;
        Ok(())
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        let mut output = self.output.lock().unwrap_or_else(PoisonError::into_inner);
        let room = self.max_rows.saturating_sub(output.rows.len());
        if rows.len() > room {
            output.rows.extend(rows.into_iter().take(room));
            output.truncated = true;
            return Ok(SinkFlow::Stop);
        }
        output.rows.extend(rows);
        Ok(SinkFlow::Continue)
    }

    /// Hidden columns are dropped by where they come from (`hidden_query.rs`).
    fn wants_sources(&self) -> bool {
        true
    }
}

pub(super) struct Discard;

impl BatchSink for Discard {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, _rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        Ok(SinkFlow::Continue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Cell;

    fn row(value: i64) -> Row {
        vec![Cell::Int(value)]
    }

    #[test]
    fn the_sink_stops_at_the_first_row_past_the_cap() {
        let sink = CappedSink::new(3);
        assert_eq!(sink.rows(vec![row(1), row(2)]).unwrap(), SinkFlow::Continue);
        assert_eq!(sink.rows(vec![row(3), row(4)]).unwrap(), SinkFlow::Stop);
        let output = sink.into_output();
        assert_eq!(output.rows.len(), 3);
        assert!(output.truncated);
    }

    #[test]
    fn exactly_the_cap_is_not_truncated() {
        let sink = CappedSink::new(2);
        assert_eq!(sink.rows(vec![row(1), row(2)]).unwrap(), SinkFlow::Continue);
        assert!(!sink.into_output().truncated);
    }
}
