//! What the user does with a session's transaction: manual commit mode, Commit and Rollback, and the changes
//! made outside the editor that must join the open transaction or wait for it to end.

use std::sync::Arc;

use crate::domain::DriverError;
use crate::drivers::{QueryExecutor, SessionContinuity};

use super::error::SessionError;
use super::pool::{ExclusiveSession, NoRows, Reserved, SessionPool};
use super::transaction::{self, TransactionRefusal, TransactionState};

/// Commit mode and transaction control on the pool's sessions.
pub struct TransactionControl {
    pool: Arc<SessionPool>,
}

impl TransactionControl {
    pub(super) fn new(pool: Arc<SessionPool>) -> Self {
        Self { pool }
    }

    /// The session's commit mode and its open transaction, if any.
    pub fn transaction_state(&self, session_id: &str) -> Result<TransactionState, SessionError> {
        Ok(self.pool.session(session_id)?.transaction_state())
    }

    /// Turns manual commit mode on or off. With it on, the next statement that may change something opens a
    /// transaction that stays open until [`TransactionControl::commit`] or [`TransactionControl::rollback`]. Turning it off leaves an open
    /// transaction open: the window asks the user to end it first.
    pub fn set_manual_commit(
        &self,
        session_id: &str,
        manual: bool,
    ) -> Result<TransactionState, SessionError> {
        let open = self.pool.session(session_id)?;
        open.transaction.set_manual(manual);
        Ok(self.pool.emit_transaction(session_id, &open))
    }

    /// Whether manual commit mode opens the transaction before any statement, plain reads included, instead
    /// of only before one that may change something (the default).
    pub fn set_begin_on_reads(
        &self,
        session_id: &str,
        begin_on_reads: bool,
    ) -> Result<(), SessionError> {
        self.pool
            .session(session_id)?
            .transaction
            .set_begin_on_reads(begin_on_reads);
        Ok(())
    }

    /// Commits the session's open transaction. One where a statement failed (PostgreSQL aborts it) is
    /// refused with [`TransactionRefusal::TransactionFailed`]: a `COMMIT` would roll it back while looking
    /// like a success.
    pub async fn commit(&self, session_id: &str) -> Result<TransactionState, SessionError> {
        let reserved = self.pool.reserve_for_statement(session_id).await?;
        let snapshot = reserved.session.snapshot();
        if snapshot.in_transaction && snapshot.transaction_failed {
            return Err(TransactionRefusal::TransactionFailed.into());
        }
        self.end_transaction(session_id, &reserved, transaction::COMMIT)
            .await
    }

    /// Rolls back the session's open transaction.
    pub async fn rollback(&self, session_id: &str) -> Result<TransactionState, SessionError> {
        let reserved = self.pool.reserve_for_statement(session_id).await?;
        self.end_transaction(session_id, &reserved, transaction::ROLLBACK)
            .await
    }

    async fn end_transaction(
        &self,
        session_id: &str,
        reserved: &Reserved,
        sql: &str,
    ) -> Result<TransactionState, SessionError> {
        let outcome = reserved.session.execute(sql, &[], &NoRows).await;
        match outcome {
            Ok(_) => {}
            Err(DriverError::ConnectionLost { message }) => {
                return Err(self
                    .pool
                    .after_lost(session_id, reserved, message, true)
                    .await);
            }
            Err(error) => {
                self.pool.emit_transaction(session_id, &reserved.open);
                return Err(error.into());
            }
        }
        reserved.open.transaction.ended();
        Ok(self.pool.emit_transaction(session_id, &reserved.open))
    }

    /// [`SessionPool::exclusive`] for changes the user makes outside the editor (saving grid edits): in
    /// manual commit mode a transaction is opened first when none is, so they wait for Commit too. Report
    /// what ran with [`TransactionControl::count_statements_of`].
    pub async fn exclusive_for_changes(
        &self,
        session_id: &str,
    ) -> Result<ExclusiveSession, SessionError> {
        let reserved = self.pool.reserve_for_statement(session_id).await?;
        self.pool
            .begin_if_manual(session_id, &reserved.open, &reserved.session)
            .await?;
        Ok(reserved.into())
    }

    /// [`SessionPool::exclusive`] for work that runs a transaction of its own and commits it (an import,
    /// schema changes from the diagram): refused with [`TransactionRefusal::TransactionOpen`] while a
    /// transaction is open, since its `BEGIN` or `COMMIT` would end the user's.
    pub async fn exclusive_outside_transaction(
        &self,
        session_id: &str,
    ) -> Result<ExclusiveSession, SessionError> {
        let reserved = self.pool.reserve_for_statement(session_id).await?;
        if reserved.session.snapshot().in_transaction {
            return Err(TransactionRefusal::TransactionOpen.into());
        }
        Ok(reserved.into())
    }

    /// Counts `count` statements that ran on the session outside [`StatementRunner::run`](crate::sessions::StatementRunner::run) (saved grid edits)
    /// in its open transaction, and tells the window.
    pub fn count_statements_of(&self, session_id: &str, count: u64) -> Result<(), SessionError> {
        let open = self.pool.session(session_id)?;
        self.pool.count_statements(session_id, &open, count);
        Ok(())
    }
}
