use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures_util::{Stream, StreamExt};
use mysql_async::consts::StatusFlags;
use mysql_async::prelude::{Protocol, Queryable};
use mysql_async::{Column, Conn, Error, Opts, OptsBuilder, Params, QueryResult, Value};

use crate::domain::{
    Cell, DriverError, EngineKind, MAX_SERVER_MESSAGES, QuerySummary, Row, ServerMessage,
};
use crate::drivers::running::RunningFlag;
use crate::drivers::session_zone::{self, SessionZone};
use crate::drivers::timeout::{self, CancelRequest};
use crate::drivers::{BatchSink, QueryCanceller, QueryExecutor, SessionTimeZone, SinkFlow, settle};

use super::connector;
use super::errors::{self, Phase};
use super::geometry::{LATITUDE_FIRST_QUERY, WktStyle};
use super::guards;
use super::params;
use super::types::{CellDecoder, result_column};
use super::zone;

/// Rows per batch sent to the sink. A starting point from the IPC design; tune it with measurements.
pub(super) const BATCH_SIZE: usize = 500;

/// `ER_UNSUPPORTED_PS`: the statement cannot be prepared (`CREATE PROCEDURE`, `LOCK TABLES`, `USE`, …).
const ER_UNSUPPORTED_PS: u16 = 1295;
/// `ER_NO_SUCH_THREAD`: `KILL` found no such connection (the session is already gone).
const ER_NO_SUCH_THREAD: u16 = 1094;

/// An open MySQL connection. Statements run one at a time (mysql_async needs `&mut Conn`); `cancel` does
/// not wait for that lock, it kills the running statement from a second connection.
pub struct MySqlSession {
    pub(super) conn: tokio::sync::Mutex<Conn>,
    /// The server's id for this connection, the target of `KILL QUERY`.
    connection_id: u32,
    /// The options the session connected with (TLS included), without a default database, for the short
    /// `KILL QUERY` connection. They hold the password, so the session has no `Debug`.
    kill_opts: Opts,
    /// Whether a statement is running, so `cancel` with nothing running kills nothing.
    running: RunningFlag,
    /// Whether `cancel` was called for the current statement, to tell a cancel from a timeout.
    cancel_request: CancelRequest,
    /// The session's `time_zone`, which `TIMESTAMP` values are in. Read when the session opens and after each
    /// statement that can change it (see `session_zone::may_change_time_zone`).
    zone: Mutex<Arc<SessionZone>>,
    /// How the server writes WKT (on MySQL, the geographic SRSs that put latitude first), so geometries read
    /// as `ST_AsText` writes them. Read once when the session opens; an SRS created later is shown longitude
    /// first.
    wkt_style: Arc<WktStyle>,
    /// The raw `time_zone` setting and the current database, as last read, for a reconnect (see
    /// `continuity.rs`).
    pub(super) settings: Mutex<Settings>,
    /// The server's `SERVER_STATUS_IN_TRANS` flag after the last statement that ended with an OK packet.
    pub(super) in_transaction: AtomicBool,
    /// What the server's version string says it is, read when the session opened.
    engine: EngineKind,
    /// Whether the server's statement limit may still hold a statement's timeout (see `arm_timeout`).
    timeout_armed: AtomicBool,
}

/// What [`read_settings`] found.
#[derive(Debug, Clone, Default)]
pub(super) struct Settings {
    pub(super) time_zone: Option<String>,
    pub(super) database: Option<String>,
}

impl MySqlSession {
    pub(super) async fn new(mut conn: Conn, opts: Opts) -> Self {
        let (zone, settings) = read_settings(&mut conn).await;
        let engine = read_engine(&mut conn).await;
        let wkt_style = read_wkt_style(&mut conn, engine).await;
        let connection_id = conn.id();
        let kill_opts = OptsBuilder::from_opts(opts).db_name(None::<String>).into();
        Self {
            conn: tokio::sync::Mutex::new(conn),
            connection_id,
            kill_opts,
            running: RunningFlag::default(),
            cancel_request: CancelRequest::default(),
            zone: Mutex::new(Arc::new(zone)),
            wkt_style: Arc::new(wkt_style),
            settings: Mutex::new(settings),
            in_transaction: AtomicBool::new(false),
            engine,
            timeout_armed: AtomicBool::new(false),
        }
    }

    /// Whether the server is MySQL or MariaDB; the catalogs differ in a few columns.
    pub(super) fn engine(&self) -> EngineKind {
        self.engine
    }

    fn zone(&self) -> Arc<SessionZone> {
        // The lock only guards an `Arc` swap, so a poisoned lock still holds a valid value.
        let guard = self.zone.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&guard)
    }

    /// Reads the zone and the database again after a statement that may have changed them.
    pub(super) async fn refresh_settings(&self, conn: &mut Conn) {
        let (zone, settings) = read_settings(conn).await;
        *self.zone.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(zone);
        // A failed read keeps what was known, so a reconnect still restores it.
        if settings.time_zone.is_some() {
            *self.settings.lock().unwrap_or_else(PoisonError::into_inner) = settings;
        }
    }

    /// Takes the transaction flag from the last OK packet. After an error there is none, and the
    /// transaction (if any) is still open, so the flag stays as it was.
    fn track_transaction(&self, conn: &Conn) {
        if let Some(ok) = conn.last_ok_packet() {
            let open = ok
                .status_flags()
                .contains(StatusFlags::SERVER_STATUS_IN_TRANS);
            self.in_transaction.store(open, Ordering::SeqCst);
        }
    }

    /// Prepares and runs the statement with the binary protocol. MySQL refuses to prepare more than one
    /// statement (`ER_PARSE_ERROR`), which is how scripts are rejected even though mysql_async always enables
    /// multi-statements for the text protocol. The few statements MySQL cannot prepare at all
    /// (`ER_UNSUPPORTED_PS`) run with the text protocol; the server only reports that after parsing the whole
    /// text as one statement, so a script never reaches the text protocol.
    async fn run(
        &self,
        conn: &mut Conn,
        sql: &str,
        params: Params,
        sink: &dyn BatchSink,
    ) -> Result<Outcome, DriverError> {
        // Preparing replaces the diagnostics area, so these would read the prepare's own outcome instead of
        // the previous statement's warnings.
        if params == Params::Empty && reads_diagnostics(guards::skip_leading_comments(sql)) {
            let result = conn.query_iter(sql).await.map_err(session_error)?;
            return self.consume(result, sink).await;
        }
        let statement = match conn.prep(sql).await {
            Ok(statement) => statement,
            Err(error) if is_unsupported_in_prepared(&error) && params == Params::Empty => {
                let result = conn.query_iter(sql).await.map_err(session_error)?;
                return self.consume(result, sink).await;
            }
            Err(error) => return Err(session_error(error)),
        };
        let result = conn
            .exec_iter(statement, params)
            .await
            .map_err(session_error)?;
        self.consume(result, sink).await
    }

    /// Streams the first result set to the sink and reads past the rest (`CALL` can return several), so the
    /// connection is ready for the next statement.
    async fn consume<P>(
        &self,
        mut result: QueryResult<'_, '_, P>,
        sink: &dyn BatchSink,
    ) -> Result<Outcome, DriverError>
    where
        P: Protocol + Unpin,
    {
        let columns: Arc<[Column]> = result.columns().unwrap_or_else(|| Arc::from(Vec::new()));
        let zone = self.zone();
        let decoders: Vec<CellDecoder> = columns
            .iter()
            .map(|column| CellDecoder::for_column(column, &zone, &self.wkt_style))
            .collect();
        let metas = columns
            .iter()
            .zip(&decoders)
            .map(|(column, decoder)| result_column(column, decoder))
            .collect();
        if let Err(error) = sink.columns(metas) {
            self.abandon(result).await;
            return Err(error);
        }

        if decoders.is_empty() {
            let rows_affected = result.affected_rows();
            result.drop_result().await.map_err(session_error)?;
            return Ok(Outcome {
                rows_returned: 0,
                rows_affected: Some(rows_affected),
                stopped_early: false,
            });
        }

        let streamed = match result.stream::<mysql_async::Row>().await {
            Ok(Some(rows)) => {
                let mut rows = pin!(rows.map(|row| row.map_err(session_error)));
                stream_in_batches(&mut rows, |row| decode_row(row, &decoders), sink).await
            }
            Ok(None) => Ok(Streamed {
                sent: 0,
                stopped: false,
            }),
            Err(error) => Err(StreamError::Source(session_error(error))),
        };
        match streamed {
            Ok(Streamed { sent, stopped }) => {
                if stopped {
                    // The sink has all it wants: kill the statement, then read the rest of the result
                    // undecoded until the statement ended on the wire, so the kill cannot hit the next one.
                    self.abandon(result).await;
                } else {
                    result.drop_result().await.map_err(session_error)?;
                }
                Ok(Outcome {
                    rows_returned: sent,
                    rows_affected: None,
                    stopped_early: stopped,
                })
            }
            // The server sends nothing after an error, so there is nothing to drain.
            Err(StreamError::Source(error)) => Err(error),
            Err(StreamError::Sink(error)) => {
                self.abandon(result).await;
                Err(error)
            }
        }
    }

    /// Nobody reads the rest of the result, but the server would keep sending it and the session's next
    /// statement would wait behind it: kill the statement on the server, then read the rest of the result
    /// (without decoding it) until the statement ended.
    async fn abandon<P>(&self, result: QueryResult<'_, '_, P>)
    where
        P: Protocol + Unpin,
    {
        if let Err(error) = self.kill_query().await {
            log::warn!("could not stop a MySQL statement nobody reads: {error}");
        }
        match result.drop_result().await {
            Ok(()) => {}
            Err(error) if errors::is_interrupted(&error) => {}
            Err(error) => {
                log::warn!("MySQL statement failed while its result was discarded: {error}")
            }
        }
    }

    /// The warnings of the statement that just finished, when its last OK packet counted any. A failure to
    /// read them is logged and gives none: the statement itself succeeded.
    async fn warnings(&self, conn: &mut Conn) -> Vec<ServerMessage> {
        let count = conn.last_ok_packet().map_or(0, |ok| ok.warnings());
        if count == 0 {
            return Vec::new();
        }
        let query = format!("SHOW WARNINGS LIMIT {MAX_SERVER_MESSAGES}");
        match conn.query::<(String, u32, String), _>(query).await {
            Ok(rows) => rows
                .into_iter()
                .map(|(level, code, message)| ServerMessage {
                    severity: level,
                    message,
                    detail: None,
                    hint: None,
                    code: Some(code.to_string()),
                })
                .collect(),
            Err(error) => {
                log::warn!("could not read the MySQL warnings: {error}");
                Vec::new()
            }
        }
    }

    /// `KILL QUERY` over a short-lived connection with the session's options. It stops the statement and
    /// leaves the session's connection open.
    async fn kill_query(&self) -> Result<(), DriverError> {
        let mut killer = connector::open(self.kill_opts.clone()).await?;
        let killed = killer
            .query_drop(format!("KILL QUERY {}", self.connection_id))
            .await;
        if let Err(error) = killer.disconnect().await {
            log::warn!("could not close the MySQL connection used to cancel: {error}");
        }
        match killed {
            Ok(()) => Ok(()),
            Err(Error::Server(server)) if server.code == ER_NO_SUCH_THREAD => Ok(()),
            Err(error) => Err(errors::map_error(&error, Phase::Session)),
        }
    }
}

#[async_trait]
impl QueryExecutor for MySqlSession {
    /// With a `timeout` the server stops a statement that runs longer (see `arm_timeout`) and a timer on
    /// this side kills any other statement (`KILL QUERY`); either way the call fails with `TimedOut`, while a
    /// `cancel` stays `Cancelled`.
    async fn execute_with_timeout(
        &self,
        sql: &str,
        params: &[Cell],
        sink: &dyn BatchSink,
        timeout: Option<Duration>,
    ) -> Result<QuerySummary, DriverError> {
        let started = Instant::now();
        guards::check_statement(sql)?;
        let zone = self.zone();
        let zoned = match self.engine {
            EngineKind::MariaDb => params::ZonedTimestamps::InSessionZone(&zone),
            _ => params::ZonedTimestamps::WithOffset,
        };
        let params = params::to_params(params, zoned)?;

        let mut conn = self.conn.lock().await;
        let _running = self.running.start();
        self.cancel_request.clear();
        let statement = guards::skip_leading_comments(sql);
        // Every `SET` clears the diagnostics area, so a statement that reads it gets no `SET` before it,
        // and one that leaves something in it (warnings, an error) gets no `SET` after it: the limit is
        // lifted before the next statement instead.
        let reads_diagnostics = reads_diagnostics(statement);
        if !reads_diagnostics {
            match timeout {
                Some(timeout) => self.arm_timeout(&mut conn, timeout).await,
                None => self.disarm_timeout(&mut conn).await,
            }
        }
        let outcome = match timeout {
            Some(timeout) => {
                let outcome = self.run_until(&mut conn, sql, params, sink, timeout).await;
                timeout::classify_interrupt(outcome, Some(timeout), &self.cancel_request)
            }
            None => self.run(&mut conn, sql, params, sink).await,
        };
        // Before anything else runs on the connection: the next statement resets the warning count, and
        // the next OK packet replaces the one these read.
        let messages = if outcome.is_ok() {
            self.track_transaction(&conn);
            self.warnings(&mut conn).await
        } else {
            Vec::new()
        };
        if outcome.is_ok() && messages.is_empty() && !reads_diagnostics {
            self.disarm_timeout(&mut conn).await;
        }
        let outcome = outcome?;
        if session_zone::may_change_time_zone(statement) || is_use(statement) {
            self.refresh_settings(&mut conn).await;
        }
        Ok(QuerySummary {
            rows_returned: outcome.rows_returned,
            rows_affected: outcome.rows_affected,
            elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            time_zone: self.time_zone(),
            stopped_early: outcome.stopped_early,
            messages,
        })
    }
}

impl MySqlSession {
    /// Sets the server's own statement limit for the next statement: MySQL's `max_execution_time` stops a
    /// `SELECT` that runs longer, MariaDB's `max_statement_time` (in seconds) any statement. MySQL's covers
    /// nothing but `SELECT`, so [`MySqlSession::run_until`] adds a timer on this side. A server that refuses
    /// the `SET` still has the timer.
    async fn arm_timeout(&self, conn: &mut Conn, timeout: Duration) {
        // Marked before the `SET`: one that fails half way may still have applied.
        self.timeout_armed.store(true, Ordering::SeqCst);
        let millis = timeout::server_millis(timeout);
        let set = match self.engine {
            EngineKind::MariaDb => format!(
                "SET SESSION max_statement_time = {}.{:03}",
                millis / 1000,
                millis % 1000
            ),
            _ => format!("SET SESSION max_execution_time = {millis}"),
        };
        if let Err(error) = conn.query_drop(set).await {
            log::debug!("could not set the server's statement time limit: {error}");
        }
    }

    /// Gives the statement limit back to the server's default, so browsing and exports on this session run
    /// without the editor's limit. Sends nothing when no limit is set.
    async fn disarm_timeout(&self, conn: &mut Conn) {
        if !self.timeout_armed.load(Ordering::SeqCst) {
            return;
        }
        let reset = match self.engine {
            EngineKind::MariaDb => "SET SESSION max_statement_time = DEFAULT",
            _ => "SET SESSION max_execution_time = DEFAULT",
        };
        match conn.query_drop(reset).await {
            Ok(()) => self.timeout_armed.store(false, Ordering::SeqCst),
            Err(error) => log::debug!("could not reset the server's statement time limit: {error}"),
        }
    }

    /// [`MySqlSession::run`] with a deadline: when `timeout` passes with the statement still running, kills
    /// it from a second connection (the `KILL QUERY` a cancel sends, but without marking a cancel request)
    /// and lets the run end with the server's interruption error.
    async fn run_until(
        &self,
        conn: &mut Conn,
        sql: &str,
        params: Params,
        sink: &dyn BatchSink,
        timeout: Duration,
    ) -> Result<Outcome, DriverError> {
        let mut run = pin!(self.run(conn, sql, params, sink));
        tokio::select! {
            outcome = &mut run => outcome,
            () = tokio::time::sleep(timeout) => {
                if let Err(error) = self.kill_query().await {
                    log::warn!("could not stop a MySQL statement that timed out: {error}");
                }
                run.await
            }
        }
    }
}

impl crate::drivers::ServerIdentity for MySqlSession {
    fn detected_engine(&self) -> Option<EngineKind> {
        Some(self.engine)
    }
}

impl SessionTimeZone for MySqlSession {
    fn time_zone(&self) -> Option<String> {
        Some(self.zone().label().to_owned())
    }
}

/// `time_zone` and `system_time_zone` of the connection, resolved, plus the raw `time_zone` and the
/// current database. Never an error: if the query fails the values keep no offset and the label says the
/// zone is unknown.
async fn read_settings(conn: &mut Conn) -> (SessionZone, Settings) {
    let values = conn
        .query_first::<(String, String, Option<String>), _>(
            "SELECT @@session.time_zone, @@system_time_zone, DATABASE()",
        )
        .await;
    match values {
        Ok(Some((session, system, database))) => (
            zone::resolve(&session, &system),
            Settings {
                time_zone: Some(session),
                database,
            },
        ),
        Ok(None) => (unknown_zone(), Settings::default()),
        Err(error) => {
            log::warn!("could not read the MySQL time zone: {error}");
            (unknown_zone(), Settings::default())
        }
    }
}

/// How the server writes WKT. On MySQL, the SRIDs geometries are written latitude first for; servers before
/// MySQL 8.0 have no geographic SRS (nor the table this reads), so a failure leaves the set empty.
async fn read_wkt_style(conn: &mut Conn, engine: EngineKind) -> WktStyle {
    if engine == EngineKind::MariaDb {
        return WktStyle::mariadb();
    }
    match conn.query::<u32, _>(LATITUDE_FIRST_QUERY).await {
        Ok(srids) => WktStyle::mysql(srids),
        Err(error) => {
            log::debug!("no geographic SRS axis order on this server: {error}");
            WktStyle::default()
        }
    }
}

/// MariaDB puts its name in `VERSION()` (`11.4.2-MariaDB-ubu2404`); MySQL never does. A failed read counts as
/// MySQL, the engine the driver is named for.
async fn read_engine(conn: &mut Conn) -> EngineKind {
    match conn.query_first::<String, _>("SELECT VERSION()").await {
        Ok(Some(version)) => engine_of_version(&version),
        Ok(None) => EngineKind::MySql,
        Err(error) => {
            log::debug!("could not read the server version: {error}");
            EngineKind::MySql
        }
    }
}

fn engine_of_version(version: &str) -> EngineKind {
    if version.to_ascii_lowercase().contains("mariadb") {
        return EngineKind::MariaDb;
    }
    EngineKind::MySql
}

/// Whether the statement is `USE db`, which changes the session's current database.
fn is_use(statement: &str) -> bool {
    statement
        .split_once(|character: char| character.is_whitespace() || character == '`')
        .is_some_and(|(keyword, _)| keyword.eq_ignore_ascii_case("use"))
}

/// Whether the statement reads the previous statement's diagnostics: `SHOW WARNINGS`, `SHOW ERRORS`,
/// `SHOW COUNT(*) WARNINGS|ERRORS` (with or without `LIMIT`) and `GET [CURRENT|STACKED] DIAGNOSTICS`.
fn reads_diagnostics(statement: &str) -> bool {
    let mut words = statement
        .split(|character: char| !(character.is_alphanumeric() || character == '_'))
        .filter(|word| !word.is_empty());
    let (Some(first), Some(second)) = (words.next(), words.next()) else {
        return false;
    };
    let any_of = |word: &str, keywords: &[&str]| {
        keywords
            .iter()
            .any(|keyword| word.eq_ignore_ascii_case(keyword))
    };
    (first.eq_ignore_ascii_case("show") && any_of(second, &["warnings", "errors", "count"]))
        || (first.eq_ignore_ascii_case("get")
            && any_of(second, &["diagnostics", "current", "stacked"]))
}

fn unknown_zone() -> SessionZone {
    SessionZone::without_offset("unknown (could not read the session time zone)".into())
}

#[async_trait]
impl QueryCanceller for MySqlSession {
    /// Kills the running statement with `KILL QUERY`, which the server answers with `ER_QUERY_INTERRUPTED`
    /// (mapped to `DriverError::Cancelled`). With nothing running it does nothing, so it is idempotent. Like
    /// every out-of-band cancel it is racy with a statement that is just finishing: the kill can then land
    /// between statements, where MySQL ignores it.
    async fn cancel(&self) -> Result<(), DriverError> {
        if !self.running.is_running() {
            return Ok(());
        }
        self.cancel_request.mark();
        self.kill_query().await
    }
}

/// What a statement produced, before timing is added.
struct Outcome {
    rows_returned: u64,
    rows_affected: Option<u64>,
    stopped_early: bool,
}

fn session_error(error: Error) -> DriverError {
    errors::map_error(&error, Phase::Session)
}

fn is_unsupported_in_prepared(error: &Error) -> bool {
    matches!(error, Error::Server(server) if server.code == ER_UNSUPPORTED_PS)
}

fn decode_row(row: mysql_async::Row, decoders: &[CellDecoder]) -> Row {
    decoders
        .iter()
        .zip(row.unwrap_raw())
        .map(|(decoder, value)| decoder.decode(value.unwrap_or(Value::NULL)))
        .collect()
}

/// Where [`stream_in_batches`] stopped early.
#[derive(Debug, PartialEq, Eq)]
enum StreamError {
    /// The result stream failed (a server error such as `KILL QUERY`, or the connection).
    Source(DriverError),
    /// The sink refused a batch (the frontend went away) while the server may still be sending rows; the
    /// caller stops the statement.
    Sink(DriverError),
}

/// What [`stream_in_batches`] delivered.
#[derive(Debug, PartialEq, Eq)]
struct Streamed {
    /// Rows handed to the sink.
    sent: u64,
    /// The sink answered `Stop`; the result is not at its end and the caller must stop and drain it.
    stopped: bool,
}

/// Sends decoded rows to the sink in batches of `BATCH_SIZE`, in stream order. Stops at the first stream or
/// sink error and reports a sink error apart, because then the caller must stop the statement on the
/// server. A `Stop` answer leaves the result unfinished for the caller to stop and drain.
async fn stream_in_batches<S, T, D>(
    stream: &mut S,
    decode: D,
    sink: &dyn BatchSink,
) -> Result<Streamed, StreamError>
where
    S: Stream<Item = Result<T, DriverError>> + Unpin,
    D: Fn(T) -> Row,
{
    let mut batch = Vec::with_capacity(BATCH_SIZE);
    let mut sent: u64 = 0;
    while let Some(item) = stream.next().await {
        batch.push(decode(item.map_err(StreamError::Source)?));
        if batch.len() == BATCH_SIZE {
            let (count, flow) = send(
                sink,
                std::mem::replace(&mut batch, Vec::with_capacity(BATCH_SIZE)),
            )
            .await
            .map_err(StreamError::Sink)?;
            sent += count;
            if flow == SinkFlow::Stop {
                return Ok(Streamed {
                    sent,
                    stopped: true,
                });
            }
            // Rows that are already buffered never make the stream wait, so without this a statement could
            // stream to the end without letting a cancel (or anything else on this thread) run.
            tokio::task::yield_now().await;
        }
    }
    if batch.is_empty() {
        return Ok(Streamed {
            sent,
            stopped: false,
        });
    }
    // A `Stop` on the last batch needs no draining: the stream already ended.
    let (count, _) = send(sink, batch).await.map_err(StreamError::Sink)?;
    Ok(Streamed {
        sent: sent + count,
        stopped: false,
    })
}

/// Hands `batch` to the sink and, when it pauses, waits until it says how to go on.
async fn send(sink: &dyn BatchSink, batch: Vec<Row>) -> Result<(u64, SinkFlow), DriverError> {
    let count = u64::try_from(batch.len()).unwrap_or(u64::MAX);
    let flow = sink.rows(batch)?;
    Ok((count, settle(sink, flow).await))
}

#[cfg(test)]
mod tests {

    use crate::domain::EngineKind;
    use futures_util::stream;
    use mysql_async::{Error, ServerError};

    use super::{
        BATCH_SIZE, StreamError, engine_of_version, is_unsupported_in_prepared, is_use,
        reads_diagnostics, stream_in_batches,
    };
    use crate::domain::{Cell, DriverError, Row};
    use crate::drivers::contract::{ClosedSink, RecordingSink, SinkEvent, StopAfterFirstBatchSink};

    fn decode(value: i64) -> Row {
        vec![Cell::Int(value)]
    }

    fn values(count: i64) -> impl futures_util::Stream<Item = Result<i64, DriverError>> {
        stream::iter((0..count).map(Ok))
    }

    fn batch_sizes(sink: &RecordingSink) -> Vec<usize> {
        sink.events()
            .iter()
            .map(|event| match event {
                SinkEvent::Rows(rows) => rows.len(),
                SinkEvent::Columns(_) => 0,
            })
            .collect()
    }

    #[tokio::test]
    async fn sends_full_batches_then_the_remainder() {
        let sink = RecordingSink::default();
        let total = i64::try_from(BATCH_SIZE * 2 + 3).unwrap();

        let sent = stream_in_batches(&mut values(total), decode, &sink)
            .await
            .unwrap()
            .sent;

        assert_eq!(sent, u64::try_from(total).unwrap());
        assert_eq!(batch_sizes(&sink), [BATCH_SIZE, BATCH_SIZE, 3]);
    }

    #[tokio::test]
    async fn a_stop_answer_ends_the_loop_and_leaves_the_rest_of_the_stream_unread() {
        let sink = StopAfterFirstBatchSink::default();
        let mut stream = values(i64::try_from(BATCH_SIZE * 3).unwrap());

        let streamed = stream_in_batches(&mut stream, decode, &sink).await.unwrap();

        assert!(streamed.stopped);
        assert_eq!(streamed.sent, u64::try_from(BATCH_SIZE).unwrap());
        assert_eq!(futures_util::StreamExt::count(stream).await, BATCH_SIZE * 2);
    }

    #[tokio::test]
    async fn keeps_rows_in_stream_order() {
        let sink = RecordingSink::default();

        stream_in_batches(&mut values(3), decode, &sink)
            .await
            .unwrap();

        assert_eq!(
            sink.events(),
            [SinkEvent::Rows(vec![
                vec![Cell::Int(0)],
                vec![Cell::Int(1)],
                vec![Cell::Int(2)],
            ])]
        );
    }

    #[tokio::test]
    async fn sends_nothing_for_an_empty_result() {
        let sink = RecordingSink::default();

        let sent = stream_in_batches(&mut values(0), decode, &sink)
            .await
            .unwrap()
            .sent;

        assert_eq!(sent, 0);
        assert!(sink.events().is_empty());
    }

    #[tokio::test]
    async fn reports_a_sink_failure_as_a_sink_error_so_the_caller_stops_the_statement() {
        let result = stream_in_batches(&mut values(5), decode, &ClosedSink).await;

        assert_eq!(result, Err(StreamError::Sink(DriverError::SinkClosed)));
    }

    #[tokio::test]
    async fn stops_at_a_stream_error_without_sending_the_partial_batch() {
        let sink = RecordingSink::default();
        let mut items = stream::iter([Ok(1), Err(DriverError::Cancelled), Ok(2)]);

        let result = stream_in_batches(&mut items, decode, &sink).await;

        assert_eq!(result, Err(StreamError::Source(DriverError::Cancelled)));
        assert!(sink.events().is_empty());
    }

    #[test]
    fn recognizes_statements_mysql_cannot_prepare() {
        let unsupported = Error::Server(ServerError {
            code: 1295,
            message: "This command is not supported in the prepared statement protocol yet".into(),
            state: "HY000".into(),
        });
        let syntax = Error::Server(ServerError {
            code: 1064,
            message: "You have an error in your SQL syntax".into(),
            state: "42000".into(),
        });

        assert!(is_unsupported_in_prepared(&unsupported));
        assert!(!is_unsupported_in_prepared(&syntax));
    }

    #[test]
    fn recognizes_statements_that_read_the_previous_diagnostics() {
        assert!(reads_diagnostics("SHOW WARNINGS"));
        assert!(reads_diagnostics("show errors limit 5"));
        assert!(reads_diagnostics("SHOW COUNT(*) WARNINGS"));
        assert!(reads_diagnostics("GET DIAGNOSTICS @n = NUMBER"));
        assert!(reads_diagnostics(
            "get current diagnostics condition 1 @m = MESSAGE_TEXT"
        ));
        assert!(!reads_diagnostics("SHOW TABLES"));
        assert!(!reads_diagnostics("SELECT warnings FROM t"));
        assert!(!reads_diagnostics("SHOW"));
    }

    #[test]
    fn recognizes_use_statements() {
        assert!(is_use("USE shop"));
        assert!(is_use("use `my db`"));
        assert!(is_use("use`shop`"));
        assert!(!is_use("user_count"));
        assert!(!is_use("SELECT 1"));
    }

    #[test]
    fn the_version_string_tells_mariadb_from_mysql() {
        assert_eq!(
            engine_of_version("11.4.2-MariaDB-ubu2404"),
            EngineKind::MariaDb
        );
        assert_eq!(
            engine_of_version("10.6.16-mariadb-log"),
            EngineKind::MariaDb
        );
        assert_eq!(engine_of_version("8.4.3"), EngineKind::MySql);
        assert_eq!(
            engine_of_version("8.0.36-0ubuntu0.22.04.1"),
            EngineKind::MySql
        );
    }
}
