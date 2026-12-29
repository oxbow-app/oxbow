use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures_util::{Stream, StreamExt};
use tokio_postgres::{Client, NoTls};

use crate::domain::{Cell, ColumnMeta, DriverError, QuerySummary, Row};
use crate::drivers::session_zone::{self, SessionZone};
use crate::drivers::{BatchSink, QueryCanceller, QueryExecutor, SessionTimeZone, SinkFlow, settle};

use crate::drivers::messages::MessageBuffer;
use crate::drivers::running::RunningFlag;
use crate::drivers::timeout::{self, CancelRequest};

use super::errors::{self, Phase};
use super::params::TextParam;
use super::sources;
use super::tls::Tls;
use super::types::CellDecoder;

/// Rows per batch sent to the sink. A starting point from the IPC design; tune it with measurements.
pub(super) const BATCH_SIZE: usize = 500;

/// An open PostgreSQL connection. The socket I/O runs on its own task (see `connector.rs`); dropping the
/// session closes the connection.
pub struct PostgresSession {
    pub(super) client: Client,
    tls: Tls,
    /// The session's `TimeZone` setting, which `timestamptz` values are shown in. Read when the session opens
    /// and after each statement that can change it (see `session_zone::may_change_time_zone`).
    zone: Mutex<Arc<SessionZone>>,
    /// The raw `TimeZone` setting and the database, as last read, for a reconnect (see `continuity.rs`).
    pub(super) settings: Mutex<Settings>,
    /// Whether a transaction may be open, from the statements that ran (see `transaction_effect`).
    pub(super) in_transaction: AtomicBool,
    /// Whether a statement failed inside the open transaction, which PostgreSQL then aborts (see
    /// `SessionSnapshot::transaction_failed`).
    pub(super) transaction_failed: AtomicBool,
    running: RunningFlag,
    /// Whether `cancel` was called for the current statement, to tell a cancel from a timeout.
    cancel_request: CancelRequest,
    /// Notices the connection task received, drained into each statement's summary.
    notices: Arc<MessageBuffer>,
}

/// What [`read_settings`] found.
#[derive(Debug, Clone, Default)]
pub(super) struct Settings {
    pub(super) time_zone: Option<String>,
    pub(super) database: Option<String>,
}

impl PostgresSession {
    pub(super) async fn new(client: Client, tls: Tls, notices: Arc<MessageBuffer>) -> Self {
        let (zone, settings) = read_settings(&client).await;
        Self {
            client,
            tls,
            zone: Mutex::new(Arc::new(zone)),
            settings: Mutex::new(settings),
            in_transaction: AtomicBool::new(false),
            transaction_failed: AtomicBool::new(false),
            running: RunningFlag::default(),
            cancel_request: CancelRequest::default(),
            notices,
        }
    }

    fn zone(&self) -> Arc<SessionZone> {
        // The lock only guards an `Arc` swap, so a poisoned lock still holds a valid value.
        let guard = self.zone.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&guard)
    }

    /// Reads `TimeZone` again after a statement that may have changed it.
    pub(super) async fn refresh_zone(&self) {
        let (zone, settings) = read_settings(&self.client).await;
        *self.zone.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(zone);
        // A failed read keeps what was known, so a reconnect still restores it.
        if settings.time_zone.is_some() {
            *self.settings.lock().unwrap_or_else(PoisonError::into_inner) = settings;
        }
    }
}

/// `TimeZone` (parsed, and raw) and the current database. A zone the server reports but we cannot read is
/// shown as UTC under a label that says so; if even the query fails, the label says the zone is unknown.
/// Never an error: the session is usable.
async fn read_settings(client: &Client) -> (SessionZone, Settings) {
    let values = client
        .query_one(
            "SELECT current_setting('TimeZone'), current_database()::text",
            &[],
        )
        .await
        .and_then(|row| Ok((row.try_get::<_, String>(0)?, row.try_get::<_, String>(1)?)));
    match values {
        Ok((time_zone, database)) => (
            SessionZone::parse(&time_zone),
            Settings {
                time_zone: Some(time_zone),
                database: Some(database),
            },
        ),
        Err(error) => {
            log::warn!("could not read the PostgreSQL time zone: {error}");
            (SessionZone::unrecognized_as_utc("?"), Settings::default())
        }
    }
}

impl crate::drivers::ServerIdentity for PostgresSession {}

impl SessionTimeZone for PostgresSession {
    fn time_zone(&self) -> Option<String> {
        Some(self.zone().label().to_owned())
    }
}

#[async_trait]
impl QueryExecutor for PostgresSession {
    /// With a `timeout` the server stops the statement itself (`statement_timeout`, set just for this
    /// statement); it then fails with `TimedOut`, while a `cancel` stays `Cancelled`.
    async fn execute_with_timeout(
        &self,
        sql: &str,
        params: &[Cell],
        sink: &dyn BatchSink,
        timeout: Option<Duration>,
    ) -> Result<QuerySummary, DriverError> {
        self.cancel_request.clear();
        let Some(timeout) = timeout else {
            let result = self.execute_statement(sql, params, sink).await;
            self.track_failure(sql, &result);
            return result;
        };
        self.arm_timeout(timeout).await;
        let result = self.execute_statement(sql, params, sink).await;
        if !matches!(result, Err(DriverError::ConnectionLost { .. })) {
            self.disarm_timeout().await;
        }
        let result = timeout::classify_interrupt(result, Some(timeout), &self.cancel_request);
        self.track_failure(sql, &result);
        result
    }
}

impl PostgresSession {
    /// Notes whether the open transaction is aborted after `sql`: a statement the server refused or stopped
    /// aborts it, and ending it or rolling back to a savepoint makes it usable again. Errors found before
    /// anything reached the server (an empty statement) leave it as it was.
    fn track_failure(&self, sql: &str, result: &Result<QuerySummary, DriverError>) {
        let statement = skip_leading_comments(sql);
        let reached_server = match result {
            Ok(_) => false,
            Err(DriverError::Query { code, .. }) => code.is_some(),
            Err(DriverError::Cancelled | DriverError::TimedOut { .. }) => true,
            Err(_) => false,
        };
        if reached_server && self.in_transaction.load(Ordering::SeqCst) {
            self.transaction_failed.store(true, Ordering::SeqCst);
            return;
        }
        let recovers = result.is_ok()
            && (transaction_effect(statement).is_some() || rolls_back_to_savepoint(statement));
        if recovers {
            self.transaction_failed.store(false, Ordering::SeqCst);
        }
    }

    /// `SET statement_timeout` for the next statement: the server stops it when it runs longer. The session
    /// service holds the statement lock meanwhile, so nothing else shares the setting. Where the `SET`
    /// cannot run (a failed transaction block rejects every command but `ROLLBACK`) the statement goes
    /// without a limit, and the server says why it cannot run anyway.
    async fn arm_timeout(&self, timeout: Duration) {
        let set = format!(
            "SET statement_timeout = {}",
            timeout::server_millis(timeout)
        );
        if let Err(error) = self.client.batch_execute(&set).await {
            log::debug!("could not set the PostgreSQL statement timeout: {error}");
        }
    }

    /// Gives `statement_timeout` back to the value the session opened with, so schema reads, browsing and
    /// exports on this session run without the editor's limit.
    async fn disarm_timeout(&self) {
        if let Err(error) = self.client.batch_execute("RESET statement_timeout").await {
            log::debug!("could not reset the PostgreSQL statement timeout: {error}");
        }
    }

    /// Runs one statement with the extended protocol, so each column's type is known before the first row
    /// and values arrive in binary. Parameters go in text format (see `params.rs`). Scripts with several
    /// statements are rejected by the server (`cannot insert multiple commands into a prepared statement`,
    /// SQLSTATE 42601).
    /// [`QueryExecutor::execute_with_timeout`] wraps it with the timeout.
    async fn execute_statement(
        &self,
        sql: &str,
        params: &[Cell],
        sink: &dyn BatchSink,
    ) -> Result<QuerySummary, DriverError> {
        let started = Instant::now();
        let _running = self.running.start();
        // Notices that arrived while no statement ran (for example from a previous statement that failed)
        // belong to no statement.
        self.notices.take();
        if sql.trim().is_empty() {
            return Err(DriverError::Query {
                message: "the statement is empty".into(),
                code: None,
            });
        }
        if is_copy_with_client_stream(sql) {
            // The extended protocol cannot carry COPY data; the server would wait for (or send) copy
            // messages tokio-postgres does not expect here, and the connection would get out of sync.
            return Err(DriverError::Query {
                message: "COPY with STDIN or STDOUT is not supported in the editor".into(),
                code: None,
            });
        }
        let to_driver_error =
            |error: tokio_postgres::Error| errors::map_error(&error, Phase::Session);

        let statement = self.client.prepare(sql).await.map_err(to_driver_error)?;
        let zone = self.zone();
        let decoders: Vec<CellDecoder> = statement
            .columns()
            .iter()
            .map(|column| CellDecoder::for_type(column.type_(), &zone))
            .collect();
        let mut sources = if sink.wants_sources() {
            sources::column_sources(&self.client, statement.columns())
                .await
                .map_err(to_driver_error)?
        } else {
            Vec::new()
        }
        .into_iter();
        sink.columns(
            statement
                .columns()
                .iter()
                .map(|column| {
                    let (source, is_primary_key) = sources
                        .next()
                        .flatten()
                        .map_or((None, false), |(source, key)| (Some(source), key));
                    ColumnMeta {
                        source,
                        is_primary_key,
                        ..result_column(column.name(), column.type_().name())
                    }
                })
                .collect(),
        )?;

        let rows = self
            .client
            .query_raw(&statement, params.iter().map(TextParam))
            .await
            .map_err(to_driver_error)?;
        let mut rows = pin!(rows);
        let mut results = rows.as_mut().map(|row| row.map_err(to_driver_error));
        let streamed =
            stream_in_batches(&mut results, |row| decode_row(&row, &decoders), sink).await;
        let (rows_returned, stopped_early) = match streamed {
            Ok(Streamed { sent, stopped }) => {
                if stopped {
                    self.stop_and_drain(&mut results).await?;
                }
                (sent, stopped)
            }
            Err(StreamError::Source(error)) => return Err(error),
            Err(StreamError::Sink(error)) => {
                // Nobody reads the rest of the result, but the server would keep sending it and the
                // session's next statement would wait behind it, so stop it on the server.
                if let Err(cancel_error) = self.cancel().await {
                    log::warn!(
                        "could not cancel a statement after its sink closed: {cancel_error}"
                    );
                }
                return Err(error);
            }
        };

        // Only statements without a result set report affected rows (`UPDATE`, `INSERT` without
        // `RETURNING`, DDL); for queries `rows_returned` already says it.
        let rows_affected = decoders.is_empty().then(|| rows.rows_affected()).flatten();
        if let Some(open) = transaction_effect(skip_leading_comments(sql)) {
            self.in_transaction.store(open, Ordering::SeqCst);
        }
        if session_zone::may_change_time_zone(skip_leading_comments(sql)) {
            self.refresh_zone().await;
        }
        Ok(QuerySummary {
            rows_returned,
            rows_affected,
            elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            time_zone: self.time_zone(),
            stopped_early,
            messages: self.notices.take(),
        })
    }
}

impl PostgresSession {
    /// The sink has all the rows it wants: cancel the statement, then read its result to the end without
    /// decoding. The cancel is asynchronous, so returning before the statement ended on the wire would let
    /// it land on the next statement. The expected end is the 57014 error (`Cancelled`); a statement that
    /// finished before the cancel arrived ends without one.
    async fn stop_and_drain<S>(&self, results: &mut S) -> Result<(), DriverError>
    where
        S: Stream<Item = Result<tokio_postgres::Row, DriverError>> + Unpin,
    {
        if let Err(error) = self.cancel().await {
            log::warn!("could not cancel a statement the sink stopped: {error}");
        }
        while let Some(item) = results.next().await {
            match item {
                Ok(_) => {}
                Err(DriverError::Cancelled) => return Ok(()),
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

#[async_trait]
impl QueryCanceller for PostgresSession {
    /// Asks the server to cancel whatever this session's backend is running, over a new connection that
    /// negotiates TLS like the session did. With nothing running it sends nothing: the server handles a
    /// cancel asynchronously, so one sent while idle can still land on the next statement. Like every
    /// PostgreSQL cancel, it is racy with a statement that is just finishing.
    async fn cancel(&self) -> Result<(), DriverError> {
        if !self.running.is_running() {
            return Ok(());
        }
        self.cancel_request.mark();
        let token = self.client.cancel_token();
        let result = match &self.tls {
            Tls::Disabled => token.cancel_query(NoTls).await,
            Tls::Rustls(connector) => token.cancel_query(connector.clone()).await,
        };
        result.map_err(|error| errors::map_error(&error, Phase::Connect))
    }
}

/// Query result columns: PostgreSQL does not report nullability for them, and keys only come with the
/// sources a sink asks for.
fn result_column(name: &str, type_name: &str) -> ColumnMeta {
    ColumnMeta {
        name: name.to_owned(),
        type_name: type_name.to_owned(),
        nullable: None,
        is_primary_key: false,
        source: None,
    }
}

fn decode_row(row: &tokio_postgres::Row, decoders: &[CellDecoder]) -> Result<Row, DriverError> {
    decoders
        .iter()
        .enumerate()
        .map(|(index, decoder)| {
            let raw: Option<RawValue<'_>> = row
                .try_get(index)
                .map_err(|error| errors::map_error(&error, Phase::Session))?;
            Ok(decoder.decode(raw.map(|value| value.0)))
        })
        .collect()
}

/// Where [`stream_in_batches`] stopped early.
#[derive(Debug, PartialEq, Eq)]
enum StreamError {
    /// The result stream or the decoding of a row failed.
    Source(DriverError),
    /// The sink refused a batch (the frontend went away) while the server may still be sending rows; the
    /// caller cancels the statement.
    Sink(DriverError),
}

/// What [`stream_in_batches`] delivered.
#[derive(Debug, PartialEq, Eq)]
struct Streamed {
    /// Rows handed to the sink.
    sent: u64,
    /// The sink answered `Stop`; the stream is not at its end and the caller must stop and drain it.
    stopped: bool,
}

/// Sends decoded rows to the sink in batches of `BATCH_SIZE`, in stream order. Stops at the first stream,
/// decode or sink error, and reports a sink error apart from the others: dropping the native stream early
/// only discards the rest of the result on the client side, so on a sink error the caller must cancel the
/// statement on the server, or the server keeps sending the whole result and the session's next statement
/// waits behind it. A `Stop` answer leaves the stream unfinished for the caller to stop and drain.
async fn stream_in_batches<S, T, D>(
    stream: &mut S,
    decode: D,
    sink: &dyn BatchSink,
) -> Result<Streamed, StreamError>
where
    S: Stream<Item = Result<T, DriverError>> + Unpin,
    D: Fn(T) -> Result<Row, DriverError>,
{
    let mut batch = Vec::with_capacity(BATCH_SIZE);
    let mut sent: u64 = 0;
    while let Some(item) = stream.next().await {
        let row = item.and_then(&decode).map_err(StreamError::Source)?;
        batch.push(row);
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

/// Whether `sql` is a `COPY … FROM STDIN` or `COPY … TO STDOUT`, which need the copy sub-protocol that
/// `prepare`/`query_raw` cannot speak. Looks at the first keyword after leading whitespace and comments,
/// then for `STDIN`/`STDOUT` anywhere in the statement, ignoring case. Nested block comments are not
/// tracked. A false positive (a file path containing one of the words) only costs a clear error; a false
/// negative would desynchronize the connection.
fn is_copy_with_client_stream(sql: &str) -> bool {
    let statement = skip_leading_comments(sql);
    let Some((keyword, rest)) = statement.split_at_checked(4) else {
        return false;
    };
    if !keyword.eq_ignore_ascii_case("copy")
        || rest.starts_with(|character: char| character.is_alphanumeric() || character == '_')
    {
        return false;
    }
    let upper = rest.to_ascii_uppercase();
    upper.contains("STDIN") || upper.contains("STDOUT")
}

/// How a statement that succeeded changes whether a transaction is open: `Some(true)` for `BEGIN` and
/// `START TRANSACTION`, `Some(false)` for `COMMIT`, `END`, `ABORT`, `ROLLBACK` (but not `ROLLBACK TO` a
/// savepoint) and `PREPARE TRANSACTION`, `None` for everything else. tokio-postgres does not expose the
/// server's transaction status, so this reads the statement's first keywords; a statement that fails
/// changes nothing here, which errs towards "a transaction may be open".
fn transaction_effect(statement: &str) -> Option<bool> {
    let mut words = statement
        .split(|character: char| !(character.is_alphanumeric() || character == '_'))
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_uppercase);
    let first = words.next()?;
    match first.as_str() {
        "BEGIN" | "START" => Some(true),
        // `AND CHAIN` starts a new transaction right away.
        "COMMIT" | "END" | "ABORT" => Some(and_chain(words)),
        "ROLLBACK" => {
            let rest: Vec<String> = words.collect();
            let to_savepoint = rest.iter().take(2).any(|word| word == "TO");
            (!to_savepoint).then(|| and_chain(rest.into_iter()))
        }
        "PREPARE" => (words.next().as_deref() == Some("TRANSACTION")).then_some(false),
        _ => None,
    }
}

/// Whether `statement` is `ROLLBACK [WORK | TRANSACTION] TO [SAVEPOINT] name`, which ends the aborted state of
/// a transaction without ending the transaction.
fn rolls_back_to_savepoint(statement: &str) -> bool {
    let words: Vec<String> = statement
        .split(|character: char| !(character.is_alphanumeric() || character == '_'))
        .filter(|word| !word.is_empty())
        .take(3)
        .map(str::to_ascii_uppercase)
        .collect();
    words.first().map(String::as_str) == Some("ROLLBACK")
        && words.iter().skip(1).take(2).any(|word| word == "TO")
}

/// Whether the words after `COMMIT`, `END`, `ABORT` or `ROLLBACK` say `AND CHAIN` (not `AND NO CHAIN`).
fn and_chain(words: impl Iterator<Item = String>) -> bool {
    let words: Vec<String> = words.collect();
    words
        .windows(2)
        .any(|pair| pair[0] == "AND" && pair[1] == "CHAIN")
}

/// `sql` without the whitespace, `-- line` and `/* block */` comments before its first token.
fn skip_leading_comments(sql: &str) -> &str {
    let mut rest = sql.trim_start();
    loop {
        if let Some(comment) = rest.strip_prefix("--") {
            rest = comment.find('\n').map_or("", |end| &comment[end..]);
        } else if let Some(comment) = rest.strip_prefix("/*") {
            rest = comment.find("*/").map_or("", |end| &comment[end + 2..]);
        } else {
            return rest;
        }
        rest = rest.trim_start();
    }
}

/// Hands `batch` to the sink and, when it pauses, waits until it says how to go on.
async fn send(sink: &dyn BatchSink, batch: Vec<Row>) -> Result<(u64, SinkFlow), DriverError> {
    let count = u64::try_from(batch.len()).unwrap_or(u64::MAX);
    let flow = sink.rows(batch)?;
    Ok((count, settle(sink, flow).await))
}

/// A column value in PostgreSQL's binary format, borrowed from the row, of any type.
struct RawValue<'a>(&'a [u8]);

impl<'a> tokio_postgres::types::FromSql<'a> for RawValue<'a> {
    fn from_sql(
        _ty: &tokio_postgres::types::Type,
        raw: &'a [u8],
    ) -> Result<Self, Box<dyn std::error::Error + Sync + Send>> {
        Ok(Self(raw))
    }

    fn accepts(_ty: &tokio_postgres::types::Type) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use futures_util::stream;

    use super::{
        BATCH_SIZE, StreamError, is_copy_with_client_stream, result_column,
        rolls_back_to_savepoint, stream_in_batches, transaction_effect,
    };
    use crate::domain::{Cell, DriverError, Row};
    use crate::drivers::contract::{ClosedSink, RecordingSink, SinkEvent, StopAfterFirstBatchSink};

    fn decode(value: i64) -> Result<Row, DriverError> {
        Ok(vec![Cell::Int(value)])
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

    fn values(count: i64) -> impl futures_util::Stream<Item = Result<i64, DriverError>> {
        stream::iter((0..count).map(Ok))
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
    async fn reports_a_sink_failure_as_a_sink_error_so_the_caller_cancels() {
        let result = stream_in_batches(&mut values(5), decode, &ClosedSink).await;

        assert_eq!(result, Err(StreamError::Sink(DriverError::SinkClosed)));
    }

    #[tokio::test]
    async fn reports_a_decode_failure_as_a_source_error() {
        let sink = RecordingSink::default();
        let bad_row = DriverError::Query {
            message: "bad row".into(),
            code: None,
        };
        let failing = |_: i64| -> Result<Row, DriverError> { Err(bad_row.clone()) };

        let result = stream_in_batches(&mut values(1), failing, &sink).await;

        assert_eq!(result, Err(StreamError::Source(bad_row.clone())));
    }

    #[tokio::test]
    async fn stops_at_a_stream_error_without_sending_the_partial_batch() {
        let sink = RecordingSink::default();
        let mut items = stream::iter([
            Ok(1),
            Err(DriverError::ConnectionLost {
                message: "gone".into(),
            }),
            Ok(2),
        ]);

        let result = stream_in_batches(&mut items, decode, &sink).await;

        assert!(matches!(
            result,
            Err(StreamError::Source(DriverError::ConnectionLost { .. }))
        ));
        assert!(sink.events().is_empty());
    }

    #[test]
    fn rejects_copy_from_stdin() {
        assert!(is_copy_with_client_stream("COPY items FROM STDIN"));
    }

    #[test]
    fn rejects_copy_to_stdout() {
        assert!(is_copy_with_client_stream(
            "COPY (select 1) TO STDOUT WITH (FORMAT csv)"
        ));
    }

    #[test]
    fn rejects_copy_in_lowercase() {
        assert!(is_copy_with_client_stream("copy items from stdin"));
    }

    #[test]
    fn rejects_copy_after_leading_line_comments() {
        assert!(is_copy_with_client_stream(
            "-- load the items\n  -- second line\n\tcopy items to stdout"
        ));
    }

    #[test]
    fn rejects_copy_after_a_leading_block_comment() {
        assert!(is_copy_with_client_stream(
            "/* load */ copy items from stdin"
        ));
    }

    #[test]
    fn accepts_a_select_that_mentions_copy_stdin_in_a_string() {
        assert!(!is_copy_with_client_stream("select 'copy stdin'"));
    }

    #[test]
    fn accepts_copy_to_a_server_file() {
        assert!(!is_copy_with_client_stream(
            "copy items to '/var/lib/postgresql/items.csv'"
        ));
    }

    #[test]
    fn accepts_a_statement_that_only_starts_with_the_letters_copy() {
        assert!(!is_copy_with_client_stream("copyright_stdin"));
    }

    #[test]
    fn accepts_a_statement_that_is_only_a_comment() {
        assert!(!is_copy_with_client_stream("-- copy items from stdin"));
    }

    #[test]
    fn result_columns_have_unknown_nullability_and_no_key() {
        let column = result_column("id", "int4");

        assert_eq!(column.nullable, None);
        assert!(!column.is_primary_key);
        assert_eq!(column.type_name, "int4");
    }

    #[test]
    fn begin_and_start_transaction_open_a_transaction() {
        assert_eq!(transaction_effect("BEGIN"), Some(true));
        assert_eq!(
            transaction_effect("begin isolation level serializable"),
            Some(true)
        );
        assert_eq!(
            transaction_effect("START TRANSACTION READ ONLY"),
            Some(true)
        );
    }

    #[test]
    fn commit_rollback_end_and_abort_close_it() {
        for statement in [
            "COMMIT",
            "end",
            "ABORT",
            "rollback",
            "ROLLBACK WORK",
            "PREPARE TRANSACTION 'x'",
        ] {
            assert_eq!(transaction_effect(statement), Some(false), "{statement}");
        }
    }

    #[test]
    fn ending_a_transaction_and_chain_keeps_one_open() {
        for statement in [
            "COMMIT AND CHAIN",
            "end work and chain",
            "ROLLBACK AND CHAIN",
            "abort and chain",
        ] {
            assert_eq!(transaction_effect(statement), Some(true), "{statement}");
        }
        assert_eq!(transaction_effect("COMMIT AND NO CHAIN"), Some(false));
    }

    #[test]
    fn rolling_back_to_a_savepoint_keeps_the_transaction_open() {
        assert_eq!(transaction_effect("ROLLBACK TO SAVEPOINT a"), None);
        assert_eq!(transaction_effect("rollback work to a"), None);
    }

    #[test]
    fn rolling_back_to_a_savepoint_is_told_from_ending_the_transaction() {
        assert!(rolls_back_to_savepoint("ROLLBACK TO SAVEPOINT a"));
        assert!(rolls_back_to_savepoint("rollback work to a"));
        assert!(!rolls_back_to_savepoint("ROLLBACK"));
        assert!(!rolls_back_to_savepoint("ROLLBACK AND CHAIN"));
        assert!(!rolls_back_to_savepoint("SELECT 'rollback to'"));
    }

    #[test]
    fn other_statements_leave_the_transaction_state_alone() {
        assert_eq!(transaction_effect("SELECT 1"), None);
        assert_eq!(transaction_effect("PREPARE q AS SELECT 1"), None);
        assert_eq!(transaction_effect(""), None);
    }
}
