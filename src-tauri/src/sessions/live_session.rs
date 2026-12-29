//! The connection behind an open session, replaceable when it is lost (see `SessionPool`).
//!
//! [`WatchedSession`] wraps a driver session and notices when any call fails with
//! [`DriverError::ConnectionLost`], whoever made it (a statement, an export, a grid edit, a schema read).
//! [`Link`] holds the current one and lets the session service swap in a new connection without changing
//! the session's id.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::Serialize;
use tokio::sync::Mutex as AsyncMutex;

use crate::domain::{
    Cell, ColumnMeta, DatabaseInfo, DriverError, LoginPrivileges, QuerySummary, SchemaDiagram,
    SchemaObjectRef, SchemaObjects, SchemaTree, StatementFailure, TableStructure,
};
use crate::drivers::{
    BatchSink, DatabaseCatalog, LocatedExecutor, LoginInspector, QueryCanceller, QueryExecutor,
    RowEstimator, SchemaIntrospector, SchemaObjectReader, Session, SessionContinuity,
    SessionSnapshot, SessionTimeZone, TableStructureReader,
};
use crate::tunnel::SshTunnel;

/// What the session service tells the UI about a session's connection. Sent as the Tauri event
/// `session-connection`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ConnectionEvent {
    /// The session's connection was found lost; a new one is being opened.
    Reconnecting { session_id: String },
    /// A new connection replaced the lost one. `transaction_lost`: a transaction may have been open on
    /// the lost connection, and the server rolled it back.
    Reconnected {
        session_id: String,
        transaction_lost: bool,
    },
    /// Opening the new connection failed; the session keeps the lost one and the next use tries again.
    ReconnectFailed { session_id: String, message: String },
}

/// The state of a session's connection, for a UI that missed the events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionStatus {
    Connected,
    Reconnecting,
    /// The connection is gone and the last reconnect failed (or none was tried yet).
    Lost,
}

/// Receives every [`ConnectionEvent`]. The app forwards them to the window; tests record them.
pub type ConnectionListener = Arc<dyn Fn(ConnectionEvent) + Send + Sync>;

/// A driver session that records whether its connection was lost and when it was last used.
///
/// It owns the SSH tunnel the connection goes through, if any: the tunnel lives exactly as long as the
/// connection, so replacing a lost connection drops its tunnel and the new one comes with its own.
pub(crate) struct WatchedSession {
    inner: Box<dyn Session>,
    lost: AtomicBool,
    last_used: Mutex<Instant>,
    // Declared after `inner` so the driver session is dropped (and says goodbye) before its tunnel.
    tunnel: Option<SshTunnel>,
}

impl WatchedSession {
    #[cfg(test)]
    pub(crate) fn new(inner: Box<dyn Session>) -> Self {
        Self::through(inner, None)
    }

    /// A session whose connection goes through `tunnel`.
    pub(crate) fn through(inner: Box<dyn Session>, tunnel: Option<SshTunnel>) -> Self {
        Self {
            inner,
            lost: AtomicBool::new(false),
            last_used: Mutex::new(Instant::now()),
            tunnel,
        }
    }

    /// Whether a call lost the connection, the driver saw the server close it, or the SSH tunnel under it
    /// closed (then the connection is gone too, whether the driver noticed yet or not).
    pub(crate) fn is_lost(&self) -> bool {
        self.lost.load(Ordering::SeqCst)
            || self.inner.is_known_closed()
            || self.tunnel.as_ref().is_some_and(SshTunnel::is_closed)
    }

    /// How long since the last call on the session ended.
    pub(crate) fn idle_for(&self) -> Duration {
        self.last_used
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .elapsed()
    }

    /// Notes the end of a call and whether it lost the connection.
    fn watch<T>(&self, result: Result<T, DriverError>) -> Result<T, DriverError> {
        if matches!(result, Err(DriverError::ConnectionLost { .. })) {
            self.lost.store(true, Ordering::SeqCst);
        }
        *self
            .last_used
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Instant::now();
        result
    }
}

#[async_trait]
impl QueryExecutor for WatchedSession {
    async fn execute_with_timeout(
        &self,
        sql: &str,
        params: &[Cell],
        sink: &dyn BatchSink,
        timeout: Option<Duration>,
    ) -> Result<QuerySummary, DriverError> {
        self.watch(
            self.inner
                .execute_with_timeout(sql, params, sink, timeout)
                .await,
        )
    }
}

#[async_trait]
impl QueryCanceller for WatchedSession {
    /// A failed cancel says nothing reliable about the session's own connection (it uses a second one).
    async fn cancel(&self) -> Result<(), DriverError> {
        self.inner.cancel().await
    }
}

#[async_trait]
impl SchemaIntrospector for WatchedSession {
    async fn schema(&self) -> Result<SchemaTree, DriverError> {
        self.watch(self.inner.schema().await)
    }

    async fn columns(&self, schema: &str, table: &str) -> Result<Vec<ColumnMeta>, DriverError> {
        self.watch(self.inner.columns(schema, table).await)
    }
}

#[async_trait]
impl TableStructureReader for WatchedSession {
    async fn table_structure(
        &self,
        schema: &str,
        table: &str,
    ) -> Result<TableStructure, DriverError> {
        self.watch(self.inner.table_structure(schema, table).await)
    }

    async fn schema_diagram(&self, schema: &str) -> Result<SchemaDiagram, DriverError> {
        self.watch(self.inner.schema_diagram(schema).await)
    }
}

#[async_trait]
impl SchemaObjectReader for WatchedSession {
    async fn schema_objects(&self, schema: &str) -> Result<SchemaObjects, DriverError> {
        self.watch(self.inner.schema_objects(schema).await)
    }

    async fn object_definition(
        &self,
        schema: &str,
        object: &SchemaObjectRef,
    ) -> Result<String, DriverError> {
        self.watch(self.inner.object_definition(schema, object).await)
    }
}

#[async_trait]
impl LocatedExecutor for WatchedSession {
    async fn execute_located(&self, sql: &str) -> Result<(), StatementFailure> {
        let outcome = self.inner.execute_located(sql).await;
        if let Err(failure) = &outcome
            && matches!(failure.error, DriverError::ConnectionLost { .. })
        {
            self.lost.store(true, Ordering::SeqCst);
        }
        self.watch(Ok(()))?;
        outcome
    }
}

#[async_trait]
impl DatabaseCatalog for WatchedSession {
    async fn list_databases(&self) -> Result<Vec<DatabaseInfo>, DriverError> {
        self.watch(self.inner.list_databases().await)
    }
}

#[async_trait]
impl LoginInspector for WatchedSession {
    async fn login_privileges(&self) -> Result<Option<LoginPrivileges>, DriverError> {
        self.watch(self.inner.login_privileges().await)
    }
}

#[async_trait]
impl RowEstimator for WatchedSession {
    async fn estimated_row_count(
        &self,
        schema: &str,
        table: &str,
    ) -> Result<Option<u64>, DriverError> {
        self.watch(self.inner.estimated_row_count(schema, table).await)
    }
}

impl crate::drivers::ServerIdentity for WatchedSession {
    fn detected_engine(&self) -> Option<crate::domain::EngineKind> {
        self.inner.detected_engine()
    }
}

impl SessionTimeZone for WatchedSession {
    fn time_zone(&self) -> Option<String> {
        self.inner.time_zone()
    }
}

#[async_trait]
impl crate::drivers::BackupSource for WatchedSession {
    async fn begin_backup(&self) -> Result<(), DriverError> {
        self.watch(self.inner.begin_backup().await)
    }

    async fn backup_plan(
        &self,
        scope: &crate::domain::BackupScope,
    ) -> Result<crate::domain::BackupPlan, DriverError> {
        self.watch(self.inner.backup_plan(scope).await)
    }

    async fn end_backup(&self) -> Result<(), DriverError> {
        self.watch(self.inner.end_backup().await)
    }
}

#[async_trait]
impl crate::drivers::RestoreTarget for WatchedSession {
    async fn create_database(&self, name: &str) -> Result<(), DriverError> {
        self.watch(self.inner.create_database(name).await)
    }

    async fn relation_count(&self) -> Result<u64, DriverError> {
        self.watch(self.inner.relation_count().await)
    }

    fn restores_atomically(&self) -> bool {
        self.inner.restores_atomically()
    }

    async fn begin_restore(&self) -> Result<(), DriverError> {
        self.watch(self.inner.begin_restore().await)
    }

    async fn finish_restore(&self, keep: bool) -> Result<(), DriverError> {
        self.watch(self.inner.finish_restore(keep).await)
    }
}

#[async_trait]
impl SessionContinuity for WatchedSession {
    async fn ping(&self) -> Result<(), DriverError> {
        self.watch(self.inner.ping().await)
    }

    fn is_known_closed(&self) -> bool {
        self.inner.is_known_closed()
    }

    fn snapshot(&self) -> SessionSnapshot {
        self.inner.snapshot()
    }

    async fn restore(&self, snapshot: &SessionSnapshot) -> Result<(), DriverError> {
        self.watch(self.inner.restore(snapshot).await)
    }
}

/// The current connection of one open session and what happened to the ones before it.
pub(crate) struct Link {
    current: Mutex<Arc<WatchedSession>>,
    status: Mutex<ConnectionStatus>,
    /// A transaction was lost with a connection and no statement has reported it yet. The next statement
    /// reports it instead of running, so it never runs outside the transaction the user believes open.
    transaction_lost: AtomicBool,
    /// Serializes reconnects, so two callers that find the connection lost open one new connection.
    pub(crate) reconnecting: AsyncMutex<()>,
}

impl Link {
    pub(crate) fn new(session: Arc<WatchedSession>) -> Self {
        Self {
            current: Mutex::new(session),
            status: Mutex::new(ConnectionStatus::Connected),
            transaction_lost: AtomicBool::new(false),
            reconnecting: AsyncMutex::new(()),
        }
    }

    pub(crate) fn current(&self) -> Arc<WatchedSession> {
        Arc::clone(&self.lock_current())
    }

    pub(crate) fn replace(&self, session: Arc<WatchedSession>) {
        *self.lock_current() = session;
    }

    pub(crate) fn status(&self) -> ConnectionStatus {
        let status = *self.status.lock().unwrap_or_else(PoisonError::into_inner);
        if status == ConnectionStatus::Connected && self.current().is_lost() {
            return ConnectionStatus::Lost;
        }
        status
    }

    pub(crate) fn set_status(&self, status: ConnectionStatus) {
        *self.status.lock().unwrap_or_else(PoisonError::into_inner) = status;
    }

    pub(crate) fn mark_transaction_lost(&self) {
        self.transaction_lost.store(true, Ordering::SeqCst);
    }

    /// Whether a lost transaction was waiting to be reported; it counts as reported from here on.
    pub(crate) fn take_transaction_lost(&self) -> bool {
        self.transaction_lost.swap(false, Ordering::SeqCst)
    }

    fn lock_current(&self) -> MutexGuard<'_, Arc<WatchedSession>> {
        // The lock only guards an `Arc` swap, so a poisoned lock still holds a valid value.
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ServerMessage;
    use crate::drivers::contract::RecordingSink;
    use crate::drivers::fake::FakeSession;

    #[test]
    fn events_serialize_with_a_kind_tag_and_camel_case_fields() {
        let event = ConnectionEvent::Reconnected {
            session_id: "session-1".into(),
            transaction_lost: true,
        };

        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            serde_json::json!({
                "kind": "reconnected",
                "sessionId": "session-1",
                "transactionLost": true
            })
        );
    }

    #[test]
    fn statuses_serialize_in_camel_case() {
        assert_eq!(
            serde_json::to_value(ConnectionStatus::Reconnecting).unwrap(),
            serde_json::json!("reconnecting")
        );
    }

    #[tokio::test]
    async fn a_session_starts_alive() {
        let session = WatchedSession::new(Box::new(FakeSession::with_rows(1, 1)));

        session
            .execute("select 1", &[], &RecordingSink::default())
            .await
            .unwrap();

        assert!(!session.is_lost());
    }

    #[tokio::test]
    async fn a_statements_server_messages_pass_through() {
        let notice = ServerMessage {
            severity: "NOTICE".into(),
            message: "hi".into(),
            detail: None,
            hint: None,
            code: Some("00000".into()),
        };
        let session = WatchedSession::new(Box::new(
            FakeSession::with_rows(1, 1).saying("raise", notice.clone()),
        ));

        let summary = session
            .execute("raise notice", &[], &RecordingSink::default())
            .await
            .unwrap();

        assert_eq!(summary.messages, vec![notice]);
    }

    #[tokio::test]
    async fn a_query_error_does_not_mark_the_connection_lost() {
        let session = WatchedSession::new(Box::new(FakeSession::with_rows(1, 1)));

        let result = session.columns("public", "missing").await;

        assert!(result.is_err());
        assert!(!session.is_lost());
    }

    #[test]
    fn a_connection_lost_error_marks_it_lost() {
        let session = WatchedSession::new(Box::new(FakeSession::with_rows(1, 1)));

        let result: Result<(), DriverError> = session.watch(Err(DriverError::ConnectionLost {
            message: "gone".into(),
        }));

        assert!(result.is_err());
        assert!(session.is_lost());
    }
}
