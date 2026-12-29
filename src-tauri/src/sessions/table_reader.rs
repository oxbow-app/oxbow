//! Reading a table's rows for its tab: pages of it, and how many rows it has.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::domain::{ColumnMeta, DriverError, Row};
use crate::drivers::{BatchSink, QueryExecutor, Session, SessionContinuity, SinkFlow};

use super::browse::{self, BrowseResult, PageRequest, TableTarget};
use super::error::SessionError;
use super::pool::{NoRows, SessionPool};
use super::row_count::count_rows;
use super::running_counts::RunningCounts;
use super::transaction;

/// Pages and row counts of tables, on the pool's sessions or, for a count, on a connection of its own.
pub struct TableReader {
    pool: Arc<SessionPool>,
    counts: Arc<RunningCounts>,
}

impl TableReader {
    pub(super) fn new(pool: Arc<SessionPool>, counts: Arc<RunningCounts>) -> Self {
        Self { pool, counts }
    }

    /// The sessions it reads on, for the reads built on a page (`key_row`).
    pub(super) fn pool(&self) -> &SessionPool {
        &self.pool
    }

    /// Streams one page of a table to `sink` (see `sessions::browse`).
    ///
    /// A browse only reads, so when the connection is lost before anything reached `sink` it runs once
    /// more on the new connection. Once rows were sent it fails with [`SessionError::ConnectionReset`]
    /// instead: running again would send them twice. It does not report a transaction lost earlier; the
    /// next statement does.
    pub async fn browse_table(
        &self,
        session_id: &str,
        target: TableTarget<'_>,
        page: PageRequest<'_>,
        sink: &dyn BatchSink,
    ) -> Result<BrowseResult, SessionError> {
        let mut reserved = self.pool.reserve(session_id).await?;
        let engine = reserved.open.engine;
        let watched = WatchedSink::new(sink);
        let read_only = reserved.open.config.read_only;
        let first = browse::browse_table(&*reserved.session, engine, target, page, &watched).await;
        let message = match first {
            Err(DriverError::ConnectionLost { message }) => message,
            other => return Ok(without_edits_if(read_only, other?)),
        };
        if watched.sent_anything() {
            return Err(self
                .pool
                .after_lost(session_id, &reserved, message, false)
                .await);
        }
        reserved.session = self
            .pool
            .replace_connection(session_id, &reserved.open, &reserved.session)
            .await?;
        let retry = browse::browse_table(&*reserved.session, engine, target, page, sink).await;
        match retry {
            Err(DriverError::ConnectionLost { message }) => Err(self
                .pool
                .after_lost(session_id, &reserved, message, false)
                .await),
            other => Ok(without_edits_if(read_only, other?)),
        }
    }

    /// Counts the rows of a table view (`COUNT(*)` with its filter) under the connection's query timeout.
    ///
    /// The count runs on a connection of its own, opened like the session's (same database, login and SSH
    /// tunnel) and closed when it ends: on the session's connection a slow count would hold every page,
    /// statement and schema read of the window behind it. [`TableReader::cancel_row_count`] stops it by
    /// `count_id`, which the caller chooses, and closing the session stops it too.
    pub async fn count_table_rows(
        &self,
        session_id: &str,
        count_id: &str,
        target: TableTarget<'_>,
    ) -> Result<u64, SessionError> {
        let open = self.pool.session(session_id)?;
        if open.link.current().snapshot().in_transaction {
            return self
                .count_in_transaction(session_id, count_id, target)
                .await;
        }
        let ticket = self.counts.begin(count_id, session_id)?;
        let connection: Arc<dyn Session> = Arc::new(
            self.pool
                .connector()
                .connect(&open.config, open.login.as_deref())
                .await?,
        );
        ticket.attach(Arc::clone(&connection))?;
        let timeout = open.config.query_timeout();
        Ok(count_rows(&*connection, open.engine, target, timeout).await?)
    }

    /// Counts on the session itself while it has a transaction open, so the count includes the rows the
    /// transaction changed, as the table's pages do; another connection would not see them. The count waits
    /// for the session like a statement. It runs under a savepoint: on PostgreSQL a count stopped by Stop or
    /// the timeout would otherwise abort the user's transaction.
    async fn count_in_transaction(
        &self,
        session_id: &str,
        count_id: &str,
        target: TableTarget<'_>,
    ) -> Result<u64, SessionError> {
        let ticket = self.counts.begin(count_id, session_id)?;
        let reserved = self.pool.reserve_for_statement(session_id).await?;
        let session = Arc::clone(&reserved.session);
        ticket.attach(Arc::clone(&session) as Arc<dyn Session>)?;
        let timeout = reserved.open.config.query_timeout();
        session
            .execute(transaction::COUNT_SAVEPOINT, &[], &NoRows)
            .await?;
        let counted = count_rows(&*session, reserved.open.engine, target, timeout).await;
        let undo: &[&str] = if counted.is_ok() {
            &[transaction::RELEASE_COUNT_SAVEPOINT]
        } else {
            &[
                transaction::ROLLBACK_TO_COUNT_SAVEPOINT,
                transaction::RELEASE_COUNT_SAVEPOINT,
            ]
        };
        for sql in undo {
            if let Err(error) = session.execute(sql, &[], &NoRows).await {
                log::warn!("{sql} after a row count failed: {error}");
            }
        }
        Ok(counted?)
    }

    /// Stops the row count `count_id` on the server; it then fails with `Cancelled`. A count that already
    /// ended, or an unknown id, is fine.
    pub async fn cancel_row_count(&self, count_id: &str) -> Result<(), SessionError> {
        let Some(connection) = self.counts.cancel(count_id) else {
            return Ok(());
        };
        Ok(connection.cancel().await?)
    }
}

/// A browsed page, not editable on a read-only connection.
fn without_edits_if(read_only: bool, result: BrowseResult) -> BrowseResult {
    BrowseResult {
        editable: result.editable && !read_only,
        ..result
    }
}

/// Forwards to a sink and remembers whether anything reached it, so a browse knows if it may run again.
struct WatchedSink<'a> {
    inner: &'a dyn BatchSink,
    sent: AtomicBool,
}

impl<'a> WatchedSink<'a> {
    fn new(inner: &'a dyn BatchSink) -> Self {
        Self {
            inner,
            sent: AtomicBool::new(false),
        }
    }

    fn sent_anything(&self) -> bool {
        self.sent.load(Ordering::SeqCst)
    }
}

impl BatchSink for WatchedSink<'_> {
    fn columns(&self, columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        self.sent.store(true, Ordering::SeqCst);
        self.inner.columns(columns)
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        self.sent.store(true, Ordering::SeqCst);
        self.inner.rows(rows)
    }
}
