//! Checks every driver must pass (Liskov substitution: any `Session` behaves the same way to its callers).
//!
//! Unit tests run them against the fake driver; integration tests in `tests/` run them against real
//! databases with the `contract-tests` feature.

use std::sync::Mutex;

use std::time::Duration;

use tokio::sync::Notify;

use crate::domain::{ColumnMeta, DriverError, Row};

use super::{BatchSink, Session, SinkFlow};

/// Records everything a driver sends, in order.
#[derive(Default)]
pub struct RecordingSink {
    events: Mutex<Vec<SinkEvent>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SinkEvent {
    Columns(Vec<ColumnMeta>),
    Rows(Vec<Row>),
}

impl RecordingSink {
    pub fn events(&self) -> Vec<SinkEvent> {
        self.events
            .lock()
            .expect("sink lock is never poisoned")
            .clone()
    }
}

impl BatchSink for RecordingSink {
    fn columns(&self, columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        self.events
            .lock()
            .expect("sink lock is never poisoned")
            .push(SinkEvent::Columns(columns));
        Ok(())
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        self.events
            .lock()
            .expect("sink lock is never poisoned")
            .push(SinkEvent::Rows(rows));
        Ok(SinkFlow::Continue)
    }
}

/// A sink whose receiver went away: every send fails.
pub struct ClosedSink;

impl BatchSink for ClosedSink {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Err(DriverError::SinkClosed)
    }

    fn rows(&self, _rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        Err(DriverError::SinkClosed)
    }
}

/// How long the cancel check waits for the long statement's first rows.
const FIRST_BATCH_TIMEOUT: Duration = Duration::from_secs(60);

/// Signals the first batch of rows, so a test can act while a statement is streaming.
#[derive(Default)]
struct FirstBatchSink {
    first_batch: Notify,
}

impl BatchSink for FirstBatchSink {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, _rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        // Stores a permit when nobody waits yet, so the signal is never lost.
        self.first_batch.notify_one();
        Ok(SinkFlow::Continue)
    }
}

/// A sink that has had enough after its first batch.
#[derive(Default)]
pub struct StopAfterFirstBatchSink {
    delivered: Mutex<usize>,
}

impl StopAfterFirstBatchSink {
    /// Rows received before (and including) the batch that was answered `Stop`.
    pub fn delivered(&self) -> usize {
        *self.delivered.lock().expect("sink lock is never poisoned")
    }
}

impl BatchSink for StopAfterFirstBatchSink {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        *self.delivered.lock().expect("sink lock is never poisoned") += rows.len();
        Ok(SinkFlow::Stop)
    }
}

/// How many times the stop-then-run pair repeats: a cancel that lands late hits the next statement only
/// sometimes, so one round proves little.
const STOP_ROUNDS: usize = 20;

/// Runs every contract check. `sql` must return exactly `expected_rows` rows; `long_sql` must stream
/// rows for long enough to be cancelled after its first batch.
pub async fn assert_session_contract(
    session: &dyn Session,
    sql: &str,
    expected_rows: u64,
    long_sql: &str,
) {
    assert_columns_come_first_then_all_rows(session, sql, expected_rows).await;
    assert_closed_sink_stops_the_query(session, sql).await;
    assert_cancel_is_idempotent(session).await;
    assert_cancel_stops_a_streaming_statement(session, long_sql).await;
    assert_session_works_after_a_cancel(session, sql, expected_rows).await;
    assert_stopping_early_leaves_the_session_clean(session, sql, expected_rows, long_sql).await;
    assert_empty_statement_is_a_query_error(session).await;
}

async fn assert_columns_come_first_then_all_rows(
    session: &dyn Session,
    sql: &str,
    expected_rows: u64,
) {
    let sink = RecordingSink::default();

    let summary = session
        .execute(sql, &[], &sink)
        .await
        .expect("contract query runs");

    let events = sink.events();
    assert!(
        matches!(events.first(), Some(SinkEvent::Columns(_))),
        "columns must be sent first"
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, SinkEvent::Columns(_)))
            .count(),
        1,
        "columns must be sent exactly once"
    );
    let streamed: usize = events
        .iter()
        .map(|event| match event {
            SinkEvent::Rows(rows) => rows.len(),
            SinkEvent::Columns(_) => 0,
        })
        .sum();
    assert_eq!(streamed as u64, expected_rows, "every row must be streamed");
    assert_eq!(
        summary.rows_returned, expected_rows,
        "summary must count the streamed rows"
    );
}

async fn assert_closed_sink_stops_the_query(session: &dyn Session, sql: &str) {
    let result = session.execute(sql, &[], &ClosedSink).await;

    assert_eq!(
        result.err(),
        Some(DriverError::SinkClosed),
        "a closed sink must stop the query"
    );
}

async fn assert_cancel_is_idempotent(session: &dyn Session) {
    session
        .cancel()
        .await
        .expect("cancel with nothing running is ok");
    session.cancel().await.expect("cancelling twice is ok");
}

async fn assert_cancel_stops_a_streaming_statement(session: &dyn Session, long_sql: &str) {
    let sink = FirstBatchSink::default();

    let (result, cancelled) = tokio::join!(session.execute(long_sql, &[], &sink), async {
        // A statement that ends before its first batch would leave this waiting forever.
        tokio::time::timeout(FIRST_BATCH_TIMEOUT, sink.first_batch.notified())
            .await
            .expect("the long statement must stream a first batch");
        session.cancel().await
    });

    cancelled.expect("the cancel request is sent");
    assert_eq!(
        result.err(),
        Some(DriverError::Cancelled),
        "a cancel while rows stream must stop the statement"
    );
}

async fn assert_session_works_after_a_cancel(session: &dyn Session, sql: &str, expected_rows: u64) {
    let summary = session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .expect("the session runs statements after a cancel");

    assert_eq!(summary.rows_returned, expected_rows);
}

/// A sink that answers `Stop` after its first batch makes `execute` return `Ok` with `stopped_early` and
/// fewer rows than the statement has, and the very next statement on the session gets all its rows: the
/// stop must have ended the statement on the wire, or its asynchronous cancel lands on the next one.
async fn assert_stopping_early_leaves_the_session_clean(
    session: &dyn Session,
    sql: &str,
    expected_rows: u64,
    long_sql: &str,
) {
    for round in 0..STOP_ROUNDS {
        let sink = StopAfterFirstBatchSink::default();
        let summary = session
            .execute(sql, &[], &sink)
            .await
            .unwrap_or_else(|error| panic!("round {round}: a stop is not an error: {error:?}"));
        assert!(summary.stopped_early, "round {round}: must report the stop");
        assert!(
            summary.rows_returned < expected_rows,
            "round {round}: a stopped statement delivers fewer rows"
        );
        assert_eq!(summary.rows_returned as usize, sink.delivered());

        let summary = session
            .execute(sql, &[], &RecordingSink::default())
            .await
            .unwrap_or_else(|error| panic!("round {round}: the next statement failed: {error:?}"));
        assert_eq!(
            summary.rows_returned, expected_rows,
            "round {round}: the statement after a stop must get all its rows"
        );
        assert!(!summary.stopped_early);
    }
    // A result far larger than the client buffers, so the stop really interrupts the server.
    for round in 0..3 {
        let summary = session
            .execute(long_sql, &[], &StopAfterFirstBatchSink::default())
            .await
            .unwrap_or_else(|error| {
                panic!("long round {round}: a stop is not an error: {error:?}")
            });
        assert!(summary.stopped_early);
        let summary = session
            .execute(sql, &[], &RecordingSink::default())
            .await
            .unwrap_or_else(|error| {
                panic!("long round {round}: the next statement failed: {error:?}")
            });
        assert_eq!(summary.rows_returned, expected_rows);
    }
}

async fn assert_empty_statement_is_a_query_error(session: &dyn Session) {
    let result = session.execute("   ", &[], &RecordingSink::default()).await;

    assert!(
        matches!(result, Err(DriverError::Query { .. })),
        "an empty statement must be a query error"
    );
}

/// A [`RecordingSink`] that asks for column sources, as the editor's buffer does.
#[derive(Default)]
pub struct SourcesSink(pub RecordingSink);

impl BatchSink for SourcesSink {
    fn columns(&self, columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        self.0.columns(columns)
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        self.0.rows(rows)
    }

    fn wants_sources(&self) -> bool {
        true
    }
}
