//! Running the statements the user writes, and keeping their results for paging, sorting and exports.

use std::collections::HashMap;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::task::JoinHandle;

use crate::domain::{
    Cell, ColumnMeta, ColumnSource, DriverError, EngineKind, QuerySummary, Row, SortKey,
};
use crate::drivers::{BatchSink, QueryExecutor, Session, SessionContinuity, SessionTimeZone};
use crate::sql::{
    BoundStatement, StatementKind, bind_parameters, check_read_only, classify_statement,
};

use super::cursor::{
    CloseOnDrop, CursorCommand, CursorRemote, CursorState, OpenCursor, Progress, StatementEnd,
};
use super::edit_target::{EditTarget, edit_target};
use super::error::SessionError;
use super::live_session::WatchedSession;
use super::memory_budget::BufferCharge;
use super::pool::{OpenSession, Reserved, SessionPool};
use super::query_run::{BufferingSink, RunLimits, execute_buffered};
use super::result_order::{ColumnOrder, sorted_order};
use super::result_store::{FetchedPage, ResultSnapshot, ResultStore};
use super::row_window::clamp_page_size;
use super::transaction::{TransactionRefusal, controls_transaction};

/// What a run reports once the statement ended: the result lives in the store under `result_id`
/// and the frontend pages through it with `fetch_page`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    #[serde(flatten)]
    pub summary: QuerySummary,
    pub result_id: String,
    /// Rows kept in memory (`summary.rows_returned` says the same).
    pub rows_buffered: u64,
    /// More rows exist than were buffered.
    pub truncated: bool,
    /// The statement is paused at the cap with more rows to give: `fetch_more` reads on.
    pub can_fetch_more: bool,
    /// It paused because buffered results reached their shared memory budget, not at the row cap.
    pub at_memory_limit: bool,
    pub page_size: u64,
    /// The statement changes the schema (`CREATE`, `ALTER`, `DROP`...), so what the window shows of it is
    /// stale.
    pub changes_schema: bool,
    /// The table the grid may edit this result in; `None` keeps it read-only.
    pub edit_target: Option<EditTarget>,
    /// The table column each result column reads, in result order; `None` for a computed value. The grid
    /// follows foreign keys from them.
    pub column_sources: Vec<Option<ColumnSource>>,
}

/// What `fetch_more` read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchMoreResult {
    /// Rows the result holds now, the earlier ones included.
    pub rows_buffered: u64,
    /// More rows exist than were buffered.
    pub truncated: bool,
    /// The statement paused again with more rows to give.
    pub can_fetch_more: bool,
    /// It paused because buffered results reached their shared memory budget: a fetch reads nothing more
    /// until other results are freed.
    pub at_memory_limit: bool,
}

/// What `run` hands over as its statement pauses at the cap.
struct Paused {
    buffering: Arc<BufferingSink>,
    remote: CursorRemote,
    task: JoinHandle<StatementEnd>,
    started: Instant,
    limits: RunLimits,
    changes_schema: bool,
    edit_target: Option<EditTarget>,
    column_sources: Vec<Option<ColumnSource>>,
}

/// Runs statements on the pool's sessions and keeps their results, paused statements included.
pub struct StatementRunner {
    pool: Arc<SessionPool>,
    results: Arc<ResultStore>,
    result_cap: usize,
    cursor_idle_limit: Duration,
}

impl StatementRunner {
    pub(super) fn new(
        pool: Arc<SessionPool>,
        results: Arc<ResultStore>,
        result_cap: usize,
        cursor_idle_limit: Duration,
    ) -> Self {
        Self {
            pool,
            results,
            result_cap,
            cursor_idle_limit,
        }
    }

    /// Runs one statement once. The columns and the first page go to `sink` as rows arrive, `progress`
    /// hears how many rows are buffered meanwhile, and the rows are kept for `fetch_page`. Waits for any
    /// statement already running on the session.
    ///
    /// Past the cap the statement pauses instead of ending: the result reports `can_fetch_more`, and
    /// [`StatementRunner::fetch_more`] reads on from the same run. Anything else that needs the session closes
    /// the paused statement first.
    ///
    /// A connection found lost before the statement is sent is replaced first. One lost while the
    /// statement runs is replaced too, but the statement is not run again: it fails with
    /// [`SessionError::ConnectionReset`].
    ///
    /// With a transaction open on an engine that commits it before a schema change (MySQL, MariaDB), a
    /// schema change is refused with [`TransactionRefusal::ImplicitCommit`];
    /// [`StatementRunner::run_allowing_implicit_commit`] runs it anyway. In manual commit mode a transaction
    /// is opened first when none is, unless the statement only reads (see [`opens_manual_transaction`]).
    pub async fn run(
        &self,
        session_id: &str,
        sql: &str,
        params: &[Cell],
        page_size: Option<u64>,
        sink: Arc<dyn BatchSink>,
        progress: Progress,
    ) -> Result<RunResult, SessionError> {
        let statement = UserStatement {
            sql,
            params,
            allow_implicit_commit: false,
        };
        self.run_statement(session_id, statement, page_size, sink, progress)
            .await
    }

    /// Like [`StatementRunner::run`], for a schema change the user chose to run although the engine commits
    /// the open transaction before it.
    pub async fn run_allowing_implicit_commit(
        &self,
        session_id: &str,
        sql: &str,
        params: &[Cell],
        page_size: Option<u64>,
        sink: Arc<dyn BatchSink>,
        progress: Progress,
    ) -> Result<RunResult, SessionError> {
        let statement = UserStatement {
            sql,
            params,
            allow_implicit_commit: true,
        };
        self.run_statement(session_id, statement, page_size, sink, progress)
            .await
    }

    async fn run_statement(
        &self,
        session_id: &str,
        statement: UserStatement<'_>,
        page_size: Option<u64>,
        sink: Arc<dyn BatchSink>,
        progress: Progress,
    ) -> Result<RunResult, SessionError> {
        let UserStatement {
            sql,
            params,
            allow_implicit_commit,
        } = statement;
        let Reserved {
            open,
            session,
            guard,
        } = self.pool.reserve_for_statement(session_id).await?;
        if open.config.read_only {
            check_read_only(open.engine, sql).map_err(SessionError::ReadOnly)?;
        }
        if !allow_implicit_commit {
            refuse_implicit_commit(&open, &session, sql)?;
        }
        let begins = if open.transaction.begins_on_reads() {
            !controls_transaction(sql)
        } else {
            opens_manual_transaction(open.engine, sql)
        };
        if begins {
            self.pool
                .begin_if_manual(session_id, &open, &session)
                .await?;
        }
        let started = Instant::now();
        let limits = RunLimits {
            cap: self.result_cap,
            page_size,
            timeout: open.config.query_timeout(),
        };
        let (buffering, mut remote) = BufferingSink::new(
            sink,
            self.results.new_charge(),
            progress,
            limits.cap,
            limits.page_size,
            self.cursor_idle_limit,
        );
        let closer = CloseOnDrop::new(remote.clone());
        let task = tokio::spawn(execute_buffered(
            Arc::clone(&session) as Arc<dyn Session>,
            sql.to_owned(),
            params.to_vec(),
            limits.timeout,
            Arc::clone(&buffering),
            guard,
        ));
        let changes_schema = matches!(
            classify_statement(open.engine, sql),
            Ok(StatementKind::Schema)
        );

        if remote.settled(0).await != CursorState::Finished {
            closer.disarm();
            // A paused statement is a read that already ran far enough to count.
            self.pool.count_statements(session_id, &open, 1);
            let columns = buffering.columns();
            let edit_target = editable_target(&open, sql, &columns);
            let column_sources = sources_of(&columns);
            return self.keep_paused(
                session_id,
                &open,
                Paused {
                    buffering,
                    remote,
                    task,
                    started,
                    limits,
                    changes_schema,
                    edit_target,
                    column_sources,
                },
            );
        }
        closer.disarm();
        let (outcome, guard) = task.await.map_err(lost_task)?;
        let reserved = Reserved {
            open,
            session,
            guard,
        };
        let mut summary = match outcome {
            Ok(summary) => summary,
            Err(DriverError::ConnectionLost { message }) => {
                return Err(self
                    .pool
                    .after_lost(session_id, &reserved, message, true)
                    .await);
            }
            Err(error) => {
                // A failed statement does not count, but it may have ended or aborted the transaction.
                self.pool.count_statements(session_id, &reserved.open, 0);
                return Err(error.into());
            }
        };
        self.pool.count_statements(session_id, &reserved.open, 1);
        let rows = buffering.take_rows();
        let rows_buffered = u64::try_from(rows.len()).unwrap_or(u64::MAX);
        summary.rows_returned = rows_buffered;
        let truncated = summary.stopped_early;
        let columns = buffering.columns();
        let edit_target = editable_target(&reserved.open, sql, &columns);
        let column_sources = sources_of(&columns);
        let result_id = self.store_result(session_id, columns, rows, buffering.charge())?;
        Ok(RunResult {
            summary,
            result_id,
            rows_buffered,
            truncated,
            can_fetch_more: false,
            at_memory_limit: false,
            page_size: clamp_page_size(page_size),
            changes_schema,
            edit_target,
            column_sources,
        })
    }

    /// Stores what a run paused at the cap buffered and keeps its statement as the session's cursor. The
    /// summary is what is known so far: the server's messages come with the statement's end.
    fn keep_paused(
        &self,
        session_id: &str,
        open: &OpenSession,
        paused: Paused,
    ) -> Result<RunResult, SessionError> {
        let Paused {
            buffering,
            remote,
            task,
            started,
            limits,
            changes_schema,
            edit_target,
            column_sources,
        } = paused;
        let rows = buffering.take_rows();
        let rows_buffered = u64::try_from(rows.len()).unwrap_or(u64::MAX);
        let stored = self.store_result(session_id, buffering.columns(), rows, buffering.charge());
        let result_id = match stored {
            Ok(result_id) => result_id,
            Err(error) => {
                remote.send(CursorCommand::Close);
                return Err(error);
            }
        };
        let at_memory_limit = buffering.at_memory_limit();
        let replaced = open
            .cursor
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(OpenCursor {
                result_id: result_id.clone(),
                remote,
                sink: buffering,
                task,
            });
        // A cursor is closed before the statement lock is taken, so there is none to replace; close it anyway.
        if let Some(previous) = replaced {
            previous.remote.send(CursorCommand::Close);
        }
        Ok(RunResult {
            summary: QuerySummary {
                rows_returned: rows_buffered,
                rows_affected: None,
                elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                time_zone: open.link.current().time_zone(),
                stopped_early: false,
                messages: Vec::new(),
            },
            result_id,
            rows_buffered,
            truncated: true,
            can_fetch_more: true,
            at_memory_limit,
            page_size: clamp_page_size(limits.page_size),
            changes_schema,
            edit_target,
            column_sources,
        })
    }

    /// Reads on from a statement paused at the cap: `rows` more rows, or all of them when `None`, adding
    /// them to the result. `progress` hears how many rows the result holds meanwhile. While the results' memory
    /// budget is spent it reads nothing and says so (`at_memory_limit`). When the statement was
    /// closed (something else needed the session, or it sat unused), nothing is read and the result says it
    /// can fetch no more. Stop (`cancel`) ends a fetch and keeps what it read.
    ///
    /// A sorted result is sorted again with the new rows before this returns, so every loaded row is in the
    /// sort once the fetch is done (see [`Self::sort_result`]).
    pub async fn fetch_more(
        &self,
        result_id: &str,
        rows: Option<u64>,
        progress: Progress,
    ) -> Result<FetchMoreResult, SessionError> {
        let fetched = self.read_more(result_id, rows, progress).await?;
        let sort = self.results.sort_of(result_id);
        if !sort.is_empty() {
            self.sort_result(result_id, sort).await?;
        }
        Ok(fetched)
    }

    /// Sorts a buffered result in memory by `sort` (most significant key first; empty brings back the order
    /// the database returned) and resolves with the keys it applied: keys naming no column of the result are
    /// left out, and a name two columns share sorts by the first of them. Pages and exports then follow the
    /// sort, which compares cells by type (see `result_order::compare_cells`); NULLs come last ascending and
    /// first descending.
    ///
    /// The sort covers the rows loaded so far. A result paused at the cap holds only part of its rows: rows a
    /// later `fetch_more` reads are sorted in with the others when that fetch ends, and until then they follow
    /// the sorted ones. It runs on a blocking thread, so a result of a million rows does not hold up the async
    /// runtime, and a sort superseded by a newer one while it ran is dropped.
    pub async fn sort_result(
        &self,
        result_id: &str,
        sort: Vec<SortKey>,
    ) -> Result<Vec<SortKey>, SessionError> {
        let not_found = || SessionError::ResultNotFound {
            result_id: result_id.to_owned(),
        };
        let source = self.results.begin_sort(result_id).ok_or_else(not_found)?;
        let (applied, keys) = column_orders(&source.columns, sort);
        let order = if keys.is_empty() {
            None
        } else {
            let rows = Arc::clone(&source.rows);
            let order = tokio::task::spawn_blocking(move || sorted_order(&rows, &keys))
                .await
                .map_err(|error| {
                    log::error!("sorting result {result_id} failed: {error}");
                    SessionError::from(DriverError::Query {
                        message: "The rows could not be sorted.".to_owned(),
                        code: None,
                    })
                })?;
            Some(order)
        };
        self.results
            .finish_sort(result_id, source.generation, applied.clone(), order)
            .ok_or_else(not_found)?;
        Ok(applied)
    }

    async fn read_more(
        &self,
        result_id: &str,
        rows: Option<u64>,
        progress: Progress,
    ) -> Result<FetchMoreResult, SessionError> {
        let session_id =
            self.results
                .session_of(result_id)
                .ok_or_else(|| SessionError::ResultNotFound {
                    result_id: result_id.to_owned(),
                })?;
        let open = self.pool.session(&session_id)?;
        let closed = |rows_buffered| FetchMoreResult {
            rows_buffered,
            truncated: true,
            can_fetch_more: false,
            at_memory_limit: false,
        };
        let held = {
            let slot = open.cursor.lock().unwrap_or_else(PoisonError::into_inner);
            slot.as_ref()
                .filter(|cursor| cursor.result_id == result_id)
                .map(|cursor| (cursor.remote.clone(), Arc::clone(&cursor.sink)))
        };
        let Some((mut remote, sink)) = held else {
            return Ok(closed(
                self.results.append(result_id, Vec::new()).unwrap_or(0),
            ));
        };
        let pauses = sink.pauses();
        if !remote.send(CursorCommand::Fetch { rows, progress }) {
            return Ok(closed(
                self.results.append(result_id, Vec::new()).unwrap_or(0),
            ));
        }
        let state = remote.settled(pauses).await;
        let rows_buffered = self
            .results
            .append(result_id, sink.take_rows())
            .ok_or_else(|| SessionError::ResultNotFound {
                result_id: result_id.to_owned(),
            })?;
        if state != CursorState::Finished {
            return Ok(FetchMoreResult {
                rows_buffered,
                truncated: true,
                can_fetch_more: true,
                at_memory_limit: sink.at_memory_limit(),
            });
        }
        let ours = {
            let mut slot = open.cursor.lock().unwrap_or_else(PoisonError::into_inner);
            slot.take_if(|cursor| cursor.result_id == result_id)
        };
        // Closed under the fetch: its task ends on its own.
        let Some(cursor) = ours else {
            return Ok(closed(rows_buffered));
        };
        let (outcome, _guard) = cursor.task.await.map_err(lost_task)?;
        match outcome {
            Ok(summary) => Ok(FetchMoreResult {
                rows_buffered,
                truncated: summary.stopped_early,
                can_fetch_more: false,
                at_memory_limit: false,
            }),
            Err(DriverError::Cancelled) => Ok(closed(rows_buffered)),
            Err(error) => Err(error.into()),
        }
    }

    /// Keeps `rows` (and what they were charged) for `session_id` unless the session closed while the
    /// statement ran.
    fn store_result(
        &self,
        session_id: &str,
        columns: Vec<ColumnMeta>,
        rows: Vec<Row>,
        charge: Arc<BufferCharge>,
    ) -> Result<String, SessionError> {
        self.pool.while_open(session_id, || {
            self.results.insert(session_id, columns, rows, charge)
        })
    }

    /// Every row of a stored result and the engine of its session, for an export.
    pub fn result_snapshot(
        &self,
        result_id: &str,
    ) -> Result<(EngineKind, ResultSnapshot), SessionError> {
        let not_found = || SessionError::ResultNotFound {
            result_id: result_id.to_owned(),
        };
        let snapshot = self.results.snapshot(result_id).ok_or_else(not_found)?;
        // A result lives no longer than its session, so a missing session means a released result.
        let engine = self
            .pool
            .engine(&snapshot.session_id)
            .map_err(|_| not_found())?;
        Ok((engine, snapshot))
    }

    /// `sql` with its query parameters (`:name`, and `?` where the engine uses it) turned into the session
    /// engine's placeholders, and their values in order, for [`StatementRunner::run`]. The bound statement
    /// still goes through `run`, so a read-only connection checks it like any other.
    pub fn bind_parameters(
        &self,
        session_id: &str,
        sql: &str,
        values: &HashMap<String, Cell>,
    ) -> Result<BoundStatement, SessionError> {
        Ok(bind_parameters(self.pool.engine(session_id)?, sql, values)?)
    }

    /// One page of a stored result, from memory only.
    pub fn fetch_page(
        &self,
        result_id: &str,
        offset: u64,
        page_size: Option<u64>,
    ) -> Result<FetchedPage, SessionError> {
        self.results
            .page(result_id, offset, page_size)
            .ok_or_else(|| SessionError::ResultNotFound {
                result_id: result_id.to_owned(),
            })
    }

    /// Frees a stored result. Releasing an unknown or already released result is fine.
    pub fn release_result(&self, result_id: &str) {
        if let Some(session_id) = self.results.session_of(result_id)
            && let Ok(open) = self.pool.session(&session_id)
        {
            let mut slot = open.cursor.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(cursor) = slot.take_if(|cursor| cursor.result_id == result_id) {
                cursor.remote.send(CursorCommand::Close);
            }
        }
        self.results.release(result_id);
    }

    /// Runs one statement straight into `sink`, with the connection's query timeout: nothing is buffered
    /// for paging and no result is stored. For a statement whose few rows the caller reads itself (a
    /// plan). Waits for any statement already running on the session; Stop (`cancel`) ends it.
    pub async fn run_unbuffered(
        &self,
        session_id: &str,
        sql: &str,
        sink: &dyn BatchSink,
    ) -> Result<QuerySummary, SessionError> {
        let reserved = self.pool.reserve_for_statement(session_id).await?;
        let timeout = reserved.open.config.query_timeout();
        let outcome = reserved
            .session
            .execute_with_timeout(sql, &[], sink, timeout)
            .await;
        match outcome {
            Ok(summary) => Ok(summary),
            Err(DriverError::ConnectionLost { message }) => Err(self
                .pool
                .after_lost(session_id, &reserved, message, true)
                .await),
            Err(error) => Err(error.into()),
        }
    }
}

/// A statement the user runs, and whether they accepted that the engine commits the open transaction
/// before it.
struct UserStatement<'a> {
    sql: &'a str,
    params: &'a [Cell],
    allow_implicit_commit: bool,
}

/// Refuses a schema change while a transaction is open on an engine that would commit the transaction
/// before running it (MySQL, MariaDB), so the window can warn first.
fn refuse_implicit_commit(
    open: &OpenSession,
    session: &WatchedSession,
    sql: &str,
) -> Result<(), SessionError> {
    if crate::ddl::transactional_ddl(open.engine) || !session.snapshot().in_transaction {
        return Ok(());
    }
    if matches!(
        classify_statement(open.engine, sql),
        Ok(StatementKind::Schema)
    ) {
        return Err(TransactionRefusal::ImplicitCommit.into());
    }
    Ok(())
}

/// Where the grid's edits of an editor result go; none on a read-only connection, so its rows are not editable.
fn editable_target(open: &OpenSession, sql: &str, columns: &[ColumnMeta]) -> Option<EditTarget> {
    if open.config.read_only {
        return None;
    }
    edit_target(open.engine, sql, columns)
}

/// The table column behind each result column, for the frontend.
fn sources_of(columns: &[ColumnMeta]) -> Vec<Option<ColumnSource>> {
    columns.iter().map(|column| column.source.clone()).collect()
}

/// The keys of `sort` that name a column of the result, with their column positions. A name two columns
/// share resolves to the first; a column asked for twice keeps its first key.
fn column_orders(columns: &[ColumnMeta], sort: Vec<SortKey>) -> (Vec<SortKey>, Vec<ColumnOrder>) {
    let mut applied: Vec<SortKey> = Vec::new();
    let mut orders = Vec::new();
    for key in sort {
        let Some(column) = columns.iter().position(|column| column.name == key.column) else {
            continue;
        };
        if applied.iter().any(|kept| kept.column == key.column) {
            continue;
        }
        orders.push(ColumnOrder {
            column,
            direction: key.direction,
        });
        applied.push(key);
    }
    (applied, orders)
}

/// A statement task that panicked or was aborted: the session can no longer tell what happened to it.
fn lost_task(error: tokio::task::JoinError) -> SessionError {
    SessionError::from(DriverError::ConnectionLost {
        message: format!("the statement's task ended unexpectedly: {error}"),
    })
}

/// Whether manual commit mode opens a transaction before `sql`. A statement that only reads runs without one
/// while none is open: a `SELECT` alone would otherwise leave the connection idle in a transaction, holding
/// its snapshot and the locks of what it read (an `ALTER TABLE` elsewhere waits on them) until the user ends
/// it. Only what the classifier accepts as a plain read is spared; anything it cannot vouch for (a
/// data-modifying CTE, `FOR UPDATE`, a function with effects, a statement it does not know) opens one, as do
/// writes and schema changes. A read that changes data through a function the classifier does not know about
/// still commits on its own, as without manual commit. Statements that control the transaction themselves
/// never get one.
pub(super) fn opens_manual_transaction(engine: EngineKind, sql: &str) -> bool {
    !controls_transaction(sql)
        && !matches!(classify_statement(engine, sql), Ok(StatementKind::Read))
}
