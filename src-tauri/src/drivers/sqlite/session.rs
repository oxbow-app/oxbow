use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use rusqlite::{Connection, InterruptHandle, Statement};
use tokio::sync::mpsc;

use crate::domain::{Cell, ColumnMeta, ColumnSource, DriverError, QuerySummary, Row};
use crate::drivers::running::RunningFlag;
use crate::drivers::{
    BatchSink, QueryCanceller, QueryExecutor, SessionContinuity, SessionSnapshot, SessionTimeZone,
    SinkFlow, settle,
};

use super::errors::{driver_error, is_interrupt};
use super::values::{Declared, decode, encode};

const BATCH_SIZE: usize = 500;

/// The transaction statements callers send to every engine, in SQL SQLite does not know.
const START_READ_ONLY: &str = "START TRANSACTION READ ONLY";
const START_READ_WRITE: &str = "START TRANSACTION READ WRITE";

pub(super) struct SqliteSession {
    connection: Arc<Mutex<Connection>>,
    interrupt: Arc<InterruptHandle>,
    running: RunningFlag,
    in_transaction: Arc<AtomicBool>,
    pub(super) path: String,
    /// The folder of the copy a running backup reads (see `backup.rs`); deleted when dropped.
    pub(super) snapshot: Arc<Mutex<Option<tempfile::TempDir>>>,
}

enum Event {
    Columns(Vec<ColumnMeta>),
    Rows(Vec<Row>),
}

/// What a statement reports when its thread ends.
struct Finished {
    rows_affected: Option<u64>,
}

impl SqliteSession {
    pub(super) fn new(connection: Connection, path: String) -> Self {
        let interrupt = Arc::new(connection.get_interrupt_handle());
        Self {
            connection: Arc::new(Mutex::new(connection)),
            interrupt,
            running: RunningFlag::default(),
            in_transaction: Arc::default(),
            path,
            snapshot: Arc::default(),
        }
    }

    /// Runs `work` on a blocking thread with the connection to itself.
    pub(super) async fn with_connection<T, F>(&self, work: F) -> Result<T, DriverError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T, DriverError> + Send + 'static,
    {
        let connection = Arc::clone(&self.connection);
        tokio::task::spawn_blocking(move || {
            let connection = connection.lock().unwrap_or_else(PoisonError::into_inner);
            work(&connection)
        })
        .await
        .map_err(|error| DriverError::ConnectionLost {
            message: error.to_string(),
        })?
    }
}

#[async_trait]
impl QueryExecutor for SqliteSession {
    async fn execute_with_timeout(
        &self,
        sql: &str,
        params: &[Cell],
        sink: &dyn BatchSink,
        timeout: Option<Duration>,
    ) -> Result<QuerySummary, DriverError> {
        if sql.trim().is_empty() {
            return Err(DriverError::Query {
                message: "the statement is empty".into(),
                code: None,
            });
        }
        let started = Instant::now();
        let _running = self.running.start();
        let (sender, mut receiver) = mpsc::channel(1);
        let worker = tokio::task::spawn_blocking({
            let connection = Arc::clone(&self.connection);
            let in_transaction = Arc::clone(&self.in_transaction);
            let sql = sql.to_owned();
            let params = params.to_vec();
            move || {
                let connection = connection.lock().unwrap_or_else(PoisonError::into_inner);
                let result = run_statement(&connection, &sql, &params, &sender);
                in_transaction.store(!connection.is_autocommit(), Ordering::SeqCst);
                result
            }
        });

        let mut rows_returned = 0;
        let mut stopped_early = false;
        let mut sink_error = None;
        let mut timed_out = false;
        let deadline = tokio::time::sleep(timeout.unwrap_or(Duration::MAX / 4));
        tokio::pin!(deadline);
        loop {
            let event = tokio::select! {
                event = receiver.recv() => event,
                () = &mut deadline, if timeout.is_some() && !timed_out => {
                    timed_out = true;
                    self.interrupt.interrupt();
                    continue;
                }
            };
            let Some(event) = event else {
                break;
            };
            let flow = match event {
                Event::Columns(columns) => sink.columns(columns).map(|()| SinkFlow::Continue),
                Event::Rows(rows) => {
                    rows_returned += rows.len() as u64;
                    sink.rows(rows)
                }
            };
            // While paused, the worker thread waits at its next send: the statement stays open.
            let flow = match flow {
                Ok(flow) => Ok(settle(sink, flow).await),
                Err(error) => Err(error),
            };
            match flow {
                Ok(SinkFlow::Continue) => {}
                Ok(SinkFlow::Stop | SinkFlow::Pause) => {
                    stopped_early = true;
                    break;
                }
                Err(error) => {
                    sink_error = Some(error);
                    break;
                }
            }
        }
        // The thread stops at its next send, and the statement has ended by the time it returns.
        drop(receiver);
        let finished = worker.await.map_err(|error| DriverError::ConnectionLost {
            message: error.to_string(),
        })?;
        if let Some(error) = sink_error {
            return Err(error);
        }
        let finished = finished.map_err(|error| match error {
            Failure::Interrupted if timed_out => DriverError::TimedOut {
                seconds: timeout.map_or(0, |limit| limit.as_secs()),
            },
            Failure::Interrupted => DriverError::Cancelled,
            Failure::Driver(error) => error,
        })?;
        Ok(QuerySummary {
            rows_returned,
            rows_affected: finished.rows_affected,
            elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            time_zone: None,
            stopped_early,
            messages: Vec::new(),
        })
    }
}

enum Failure {
    Interrupted,
    Driver(DriverError),
}

impl From<rusqlite::Error> for Failure {
    fn from(error: rusqlite::Error) -> Self {
        if is_interrupt(&error) {
            return Self::Interrupted;
        }
        Self::Driver(driver_error(error))
    }
}

/// Runs one statement and sends its columns and rows. A send fails only when the receiver left, which means
/// nobody wants more rows: the statement ends here, reset when it drops.
fn run_statement(
    connection: &Connection,
    sql: &str,
    params: &[Cell],
    sender: &mpsc::Sender<Event>,
) -> Result<Finished, Failure> {
    let trimmed = sql.trim().trim_end_matches(';').trim_end();
    if trimmed.eq_ignore_ascii_case(START_READ_ONLY) {
        // `query_only` makes SQLite refuse every write and schema change until the transaction ends.
        connection.execute_batch("BEGIN; PRAGMA query_only = ON;")?;
        return finish_without_rows(sender);
    }
    if trimmed.eq_ignore_ascii_case(START_READ_WRITE) {
        connection.execute_batch("BEGIN IMMEDIATE")?;
        return finish_without_rows(sender);
    }
    let result = run_prepared(connection, sql, params, sender);
    if connection.is_autocommit() {
        // Only a read-only transaction turns it on, so ending any transaction turns it off.
        connection.execute_batch("PRAGMA query_only = OFF")?;
    }
    result
}

fn finish_without_rows(sender: &mpsc::Sender<Event>) -> Result<Finished, Failure> {
    let _ = sender.blocking_send(Event::Columns(Vec::new()));
    Ok(Finished {
        rows_affected: None,
    })
}

fn run_prepared(
    connection: &Connection,
    sql: &str,
    params: &[Cell],
    sender: &mpsc::Sender<Event>,
) -> Result<Finished, Failure> {
    let mut statement = connection.prepare(sql)?;
    for (index, param) in params.iter().enumerate() {
        statement.raw_bind_parameter(index + 1, encode(param))?;
    }
    let declared: Vec<Declared> = statement
        .columns()
        .map(|column| Declared::of(column.decl_type()))
        .collect();
    let read_only = statement.readonly();
    let changes_before = connection.total_changes();
    let columns = result_columns(&statement);
    if sender.blocking_send(Event::Columns(columns)).is_err() {
        return Ok(Finished {
            rows_affected: None,
        });
    }

    let mut rows = statement.raw_query();
    let mut batch = Vec::with_capacity(BATCH_SIZE);
    while let Some(row) = rows.next()? {
        let mut cells = Vec::with_capacity(declared.len());
        for (index, declared) in declared.iter().enumerate() {
            cells.push(decode(row.get_ref(index)?, *declared));
        }
        batch.push(cells);
        if batch.len() == BATCH_SIZE {
            let full = std::mem::replace(&mut batch, Vec::with_capacity(BATCH_SIZE));
            if sender.blocking_send(Event::Rows(full)).is_err() {
                return Ok(Finished {
                    rows_affected: None,
                });
            }
        }
    }
    drop(rows);
    if !batch.is_empty() && sender.blocking_send(Event::Rows(batch)).is_err() {
        return Ok(Finished {
            rows_affected: None,
        });
    }
    // `changes` keeps the count of the last row change, so it only counts if this statement made one.
    let changed = connection.total_changes() != changes_before;
    Ok(Finished {
        rows_affected: (!read_only && changed).then(|| connection.changes()),
    })
}

/// SQLite traces result columns to their table for free, so the source is always filled, and says which ones
/// are in their table's declared primary key (a rowid table without one has none).
fn result_columns(statement: &Statement<'_>) -> Vec<ColumnMeta> {
    statement
        .columns_with_metadata()
        .zip(statement.columns())
        .enumerate()
        .map(|(index, (column, decl))| ColumnMeta {
            name: column.name().to_owned(),
            type_name: decl.decl_type().unwrap_or_default().to_owned(),
            nullable: None,
            is_primary_key: statement
                .column_metadata(index)
                .ok()
                .flatten()
                .is_some_and(|(.., primary_key, _)| primary_key),
            source: column
                .table_name()
                .zip(column.origin_name())
                .map(|(table, origin)| ColumnSource {
                    schema: column.database_name().unwrap_or("main").to_owned(),
                    table: table.to_owned(),
                    column: origin.to_owned(),
                }),
        })
        .collect()
}

#[async_trait]
impl QueryCanceller for SqliteSession {
    /// Sent only while a statement runs, as on the other engines; SQLite ignores it otherwise anyway.
    async fn cancel(&self) -> Result<(), DriverError> {
        if self.running.is_running() {
            self.interrupt.interrupt();
        }
        Ok(())
    }
}

impl crate::drivers::ServerIdentity for SqliteSession {}

impl SessionTimeZone for SqliteSession {
    /// SQLite has no zoned type and no session zone.
    fn time_zone(&self) -> Option<String> {
        None
    }
}

#[async_trait]
impl SessionContinuity for SqliteSession {
    /// An open handle outlives its file on Unix, so the file is checked too: writes to a deleted database
    /// would seem to work and be lost.
    async fn ping(&self) -> Result<(), DriverError> {
        let path = self.path.clone();
        self.with_connection(move |connection| {
            if !std::path::Path::new(&path).is_file() {
                return Err(DriverError::ConnectionLost {
                    message: format!("the file at {path} is gone"),
                });
            }
            connection
                .query_row("SELECT 1", [], |_| Ok(()))
                .map_err(|error| DriverError::ConnectionLost {
                    message: error.to_string(),
                })
        })
        .await
    }

    fn snapshot(&self) -> SessionSnapshot {
        SessionSnapshot {
            database: None,
            time_zone: None,
            in_transaction: self.in_transaction.load(Ordering::SeqCst),
            transaction_failed: false,
        }
    }

    async fn restore(&self, _snapshot: &SessionSnapshot) -> Result<(), DriverError> {
        Ok(())
    }
}
