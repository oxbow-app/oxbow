//! The open sessions of the app, and the connection behind each one.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::future::BoxFuture;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::domain::{ColumnMeta, ConnectionConfig, DriverError, EngineKind, Row};
use crate::drivers::{
    BatchSink, QueryCanceller, QueryExecutor, Session, SessionContinuity, SessionTimeZone, SinkFlow,
};

use super::connector::{Login, SessionConnector};
use super::cursor::{CursorCommand, OpenCursor};
use super::error::{ConnectionReset, SessionError};
use super::live_session::{
    ConnectionEvent, ConnectionListener, ConnectionStatus, Link, WatchedSession,
};
use super::transaction::{
    self, TransactionEvent, TransactionListener, TransactionState, TransactionTrack,
};

/// A connection unused for this long is pinged before the next statement, so one the server or the network
/// dropped meanwhile (an idle timeout, a restart, a `KILL`) is replaced before the statement is sent
/// instead of failing it. Below it the session is trusted: PostgreSQL notices a closed socket for free, and
/// a ping per statement would add a round trip to every run.
pub const IDLE_CHECK_AFTER: Duration = Duration::from_secs(15);

/// An open session as listed to callers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSessionInfo {
    pub session_id: String,
    pub connection_id: String,
}

/// One open session. The `Arc`s let a cancel (or a close) reach the session while a statement streams
/// on it; `exclusive` serializes the statements themselves, so a transaction never interleaves with
/// another statement on the same connection.
#[derive(Clone)]
pub(super) struct OpenSession {
    pub(super) connection_id: String,
    pub(super) engine: EngineKind,
    /// The saved config as the session opened it (with the database a switch chose), to reconnect with.
    pub(super) config: Arc<ConnectionConfig>,
    /// The user it logged in as instead of the saved one, kept so a reconnect logs in as the same user.
    pub(super) login: Option<Arc<Login>>,
    pub(super) link: Arc<Link>,
    pub(super) exclusive: Arc<AsyncMutex<()>>,
    /// The paused statement whose result can fetch more rows, if any. It holds `exclusive` until closed.
    pub(super) cursor: Arc<Mutex<Option<OpenCursor>>>,
    /// The window that opened it (its label); `None` for the MCP server's sessions. A window that loads
    /// again (a reload) closes its old ones, whose ids it lost.
    pub(super) owner: Option<String>,
    /// Manual commit mode and the statements in the open transaction; see `sessions::transaction`.
    pub(super) transaction: Arc<TransactionTrack>,
}

impl OpenSession {
    pub(super) fn new(
        config: ConnectionConfig,
        login: Option<Arc<Login>>,
        session: WatchedSession,
    ) -> Self {
        Self {
            connection_id: config.id.clone(),
            engine: config.engine,
            config: Arc::new(config),
            owner: None,
            login,
            link: Arc::new(Link::new(Arc::new(session))),
            exclusive: Arc::new(AsyncMutex::new(())),
            cursor: Arc::new(Mutex::new(None)),
            transaction: Arc::default(),
        }
    }

    /// What the window shows about the transaction on the session's current connection.
    pub(super) fn transaction_state(&self) -> TransactionState {
        self.transaction
            .state(self.engine, &self.link.current().snapshot())
    }
}

/// A session reserved for one caller until dropped: no other statement runs on it meanwhile.
/// Cancels and schema reads do not wait for it.
pub struct ExclusiveSession {
    pub engine: EngineKind,
    pub session: Arc<dyn Session>,
    _guard: OwnedMutexGuard<()>,
}

impl From<Reserved> for ExclusiveSession {
    fn from(reserved: Reserved) -> Self {
        Self {
            engine: reserved.open.engine,
            session: reserved.session,
            _guard: reserved.guard,
        }
    }
}

/// A connection opened beside a session; see [`SessionPool::connect_like`].
pub struct SideConnection {
    pub session: Arc<dyn Session>,
    pub engine: EngineKind,
    /// The config it was opened with: the session's, with the database that was asked for.
    pub config: ConnectionConfig,
}

/// A session reserved by the service itself, with what it needs to reconnect.
pub(super) struct Reserved {
    pub(super) open: OpenSession,
    pub(super) session: Arc<WatchedSession>,
    pub(super) guard: OwnedMutexGuard<()>,
}

/// What another session service keeps for a session (its results, its row counts), released when the session
/// closes or moves to another database.
pub(super) trait SessionResource: Send + Sync {
    fn release<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, ()>;
}

/// The open sessions: opening and closing them, reserving one for a statement, and replacing a session's
/// connection when it is lost.
pub struct SessionPool {
    connector: Arc<SessionConnector>,
    sessions: Mutex<HashMap<String, OpenSession>>,
    next_id: AtomicU64,
    idle_check_after: Duration,
    listener: Option<ConnectionListener>,
    transaction_listener: Option<TransactionListener>,
    resources: Vec<Arc<dyn SessionResource>>,
}

impl SessionPool {
    pub(super) fn new(
        connector: Arc<SessionConnector>,
        idle_check_after: Duration,
        listener: Option<ConnectionListener>,
        transaction_listener: Option<TransactionListener>,
        resources: Vec<Arc<dyn SessionResource>>,
    ) -> Self {
        Self {
            connector,
            sessions: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            idle_check_after,
            listener,
            transaction_listener,
            resources,
        }
    }

    /// Connects with the saved config and password of `connection_id` and returns the new session's id.
    ///
    /// Session ids are `session-<n>` from a process-wide counter: they only need to be unique while the
    /// app runs, and the frontend never persists them.
    pub async fn open(&self, connection_id: &str) -> Result<String, SessionError> {
        self.open_as(connection_id, None).await
    }

    /// Like [`SessionPool::open`], for the window labelled `owner`; see [`SessionPool::owned_by`].
    pub async fn open_for_window(
        &self,
        connection_id: &str,
        owner: &str,
    ) -> Result<String, SessionError> {
        let mut open = self.connect_saved(connection_id, None, None).await?;
        open.owner = Some(owner.to_owned());
        let session_id = self.next_session_id();
        self.lock_sessions().insert(session_id.clone(), open);
        Ok(session_id)
    }

    /// Like [`SessionPool::open`], logged in as `login` instead of the saved user when given. The
    /// session's reconnects keep that login.
    pub async fn open_as(
        &self,
        connection_id: &str,
        login: Option<Login>,
    ) -> Result<String, SessionError> {
        let open = self
            .connect_saved(connection_id, None, login.map(Arc::new))
            .await?;
        let session_id = self.next_session_id();
        self.lock_sessions().insert(session_id.clone(), open);
        Ok(session_id)
    }

    /// Opens a second session like `session_id`: same connection, database, login and window. For work that
    /// must not wait behind the statements of the first one (watching the server's processes, cancelling one
    /// of them) or that must not run inside its transaction (`CREATE DATABASE`).
    pub async fn open_beside(&self, session_id: &str) -> Result<String, SessionError> {
        let current = self.session(session_id)?;
        let mut open = self
            .connect_saved(
                &current.connection_id,
                current.config.database.as_deref(),
                current.login,
            )
            .await?;
        open.owner = current.owner;
        let beside_id = self.next_session_id();
        self.lock_sessions().insert(beside_id.clone(), open);
        Ok(beside_id)
    }

    /// Whether `session_id`'s connection is read only, so nothing may change through it.
    pub fn is_read_only(&self, session_id: &str) -> Result<bool, SessionError> {
        Ok(self.session(session_id)?.config.read_only)
    }

    /// Connects with the saved config of `connection_id`, using `database` instead of the saved one when
    /// given, and `login` instead of the saved user.
    async fn connect_saved(
        &self,
        connection_id: &str,
        database: Option<&str>,
        login: Option<Arc<Login>>,
    ) -> Result<OpenSession, SessionError> {
        let (config, session) = self
            .connector
            .connect_saved(connection_id, database, login.as_deref())
            .await?;
        Ok(OpenSession::new(config, login, session))
    }

    fn next_session_id(&self) -> String {
        format!("session-{}", self.next_id.fetch_add(1, Ordering::Relaxed))
    }

    /// Moves a session to another database of the same server and returns the id of the new session.
    ///
    /// It always opens a new session with the saved connection and `database` in place of the saved one,
    /// then closes the old one and frees its results, for both engines: PostgreSQL cannot change database on
    /// a connection, and one behaviour (a new id, the old id gone) keeps callers from branching on the
    /// engine. If the new connection fails, the old session stays open and untouched. The saved connection is
    /// not modified, so opening it again later starts in its own database.
    pub async fn switch_database(
        &self,
        session_id: &str,
        database: &str,
    ) -> Result<String, SessionError> {
        let current = self.session(session_id)?;
        let mut new = self
            .connect_saved(&current.connection_id, Some(database), current.login)
            .await?;
        new.owner = current.owner;

        let new_id = self.next_session_id();
        let old = {
            let mut sessions = self.lock_sessions();
            // The old session may have been closed while the new one connected: do not resurrect it.
            let Some(old) = sessions.remove(session_id) else {
                return Err(SessionError::SessionNotFound {
                    session_id: session_id.to_owned(),
                });
            };
            sessions.insert(new_id.clone(), new);
            old
        };
        cancel_quietly(session_id, &*old.link.current()).await;
        self.release_resources(session_id).await;
        Ok(new_id)
    }

    /// Closes the session: it is forgotten at once and a statement still running on it is cancelled on
    /// the server. The connection itself closes when the last statement holding it finishes.
    pub async fn close(&self, session_id: &str) -> Result<(), SessionError> {
        let Some(open) = self.lock_sessions().remove(session_id) else {
            return Err(SessionError::SessionNotFound {
                session_id: session_id.to_owned(),
            });
        };
        close_cursor(&open);
        cancel_quietly(session_id, &*open.link.current()).await;
        self.release_resources(session_id).await;
        Ok(())
    }

    /// Deletes the saved connection and its secret, then closes its sessions. If the delete fails, the
    /// sessions stay open.
    pub async fn delete_connection(&self, connection_id: &str) -> Result<(), SessionError> {
        self.connector.delete_saved(connection_id).await?;
        self.close_for_connection(connection_id).await;
        Ok(())
    }

    /// Closes every session of `connection_id`, as [`SessionPool::close`] does.
    pub async fn close_for_connection(&self, connection_id: &str) {
        let closed: Vec<(String, OpenSession)> = {
            let mut sessions = self.lock_sessions();
            let ids: Vec<String> = sessions
                .iter()
                .filter(|(_, open)| open.connection_id == connection_id)
                .map(|(id, _)| id.clone())
                .collect();
            ids.into_iter()
                .filter_map(|id| sessions.remove(&id).map(|open| (id, open)))
                .collect()
        };
        for (session_id, open) in closed {
            close_cursor(&open);
            cancel_quietly(&session_id, &*open.link.current()).await;
            self.release_resources(&session_id).await;
        }
    }

    /// The sessions the window labelled `owner` opened, sorted, for closing them when it loads again and no
    /// longer knows their ids. The MCP server's sessions are no window's.
    pub fn owned_by(&self, owner: &str) -> Vec<String> {
        let mut ids: Vec<String> = self
            .lock_sessions()
            .iter()
            .filter(|(_, open)| open.owner.as_deref() == Some(owner))
            .map(|(id, _)| id.clone())
            .collect();
        ids.sort();
        ids
    }

    /// Whether some window has a session on `connection_id`; the MCP server's own sessions do not count.
    pub fn is_open_in_window(&self, connection_id: &str) -> bool {
        self.lock_sessions()
            .values()
            .any(|open| open.owner.is_some() && open.connection_id == connection_id)
    }

    /// The open sessions, sorted by id.
    pub fn list(&self) -> Vec<OpenSessionInfo> {
        let mut open: Vec<OpenSessionInfo> = self
            .lock_sessions()
            .iter()
            .map(|(session_id, open)| OpenSessionInfo {
                session_id: session_id.clone(),
                connection_id: open.connection_id.clone(),
            })
            .collect();
        open.sort_by(|a, b| a.session_id.cmp(&b.session_id));
        open
    }

    /// The engine of an open session.
    pub fn engine(&self, session_id: &str) -> Result<EngineKind, SessionError> {
        Ok(self.session(session_id)?.engine)
    }

    /// The saved connection `session_id` was opened with, in the database it is in now.
    pub fn connection_config(&self, session_id: &str) -> Result<ConnectionConfig, SessionError> {
        Ok((*self.session(session_id)?.config).clone())
    }

    /// Opens a connection of its own like `session_id`'s (same saved connection, login and SSH tunnel), in
    /// `database` when given, for work that must not hold the window's session or needs another database
    /// (a backup, a restore). It closes when the caller drops it; the session service does not track it.
    pub async fn connect_like(
        &self,
        session_id: &str,
        database: Option<&str>,
    ) -> Result<SideConnection, SessionError> {
        let open = self.session(session_id)?;
        let mut config = (*open.config).clone();
        if let Some(database) = database {
            config.database = Some(database.to_owned());
        }
        let session: Arc<dyn Session> = Arc::new(
            self.connector
                .connect(&config, open.login.as_deref())
                .await?,
        );
        Ok(SideConnection {
            session,
            engine: open.engine,
            config,
        })
    }

    /// Cancels the statement running on the session, if any. Does not wait for it.
    pub async fn cancel(&self, session_id: &str) -> Result<(), SessionError> {
        let session = self.session(session_id)?.link.current();
        Ok(session.cancel().await?)
    }

    /// The zone the session shows zoned timestamps in, for the UI to show before any statement runs.
    pub fn time_zone(&self, session_id: &str) -> Result<Option<String>, SessionError> {
        Ok(self.session(session_id)?.link.current().time_zone())
    }

    /// Whether the session's connection is up, being replaced, or lost.
    pub fn connection_status(&self, session_id: &str) -> Result<ConnectionStatus, SessionError> {
        Ok(self.session(session_id)?.link.status())
    }

    /// Checks the session's connection now (a ping, whatever its idle time) and replaces it if it is
    /// lost. For a "Reconnect" button; statements do the same on their own.
    pub async fn reconnect(&self, session_id: &str) -> Result<ConnectionStatus, SessionError> {
        let open = self.session(session_id)?;
        // A ping must not queue behind a running statement (it would time out and look like a loss), so
        // a busy session is only checked for a loss already seen.
        let idle = Arc::clone(&open.exclusive).try_lock_owned().ok();
        let ping_after = idle.as_ref().map(|_| Duration::ZERO);
        self.ready(session_id, &open, ping_after).await?;
        Ok(open.link.status())
    }

    /// Reserves the session for a sequence of statements (a transaction). Waits for any statement
    /// already running on it. A connection found lost is replaced first; if a transaction was lost with
    /// it and not reported yet, this fails with [`SessionError::ConnectionReset`] so the caller's
    /// statements do not run outside the transaction the user believes open.
    pub async fn exclusive(&self, session_id: &str) -> Result<ExclusiveSession, SessionError> {
        let reserved = self.reserve_for_statement(session_id).await?;
        Ok(reserved.into())
    }

    /// Runs a catalog read without reserving the session, replacing a lost connection before it and,
    /// since it only reads, running it once more when the connection is lost under it.
    pub(super) async fn read<A, T>(
        &self,
        session_id: &str,
        args: &A,
        op: impl for<'a> Fn(&'a WatchedSession, &'a A) -> BoxFuture<'a, Result<T, DriverError>>,
    ) -> Result<T, SessionError>
    where
        A: Sync + ?Sized,
    {
        let open = self.session(session_id)?;
        // A paused statement stalls the connection, so even a read that does not take the lock ends it.
        close_cursor(&open);
        // No ping: a statement may be running, and a ping would wait behind it.
        let session = self.ready(session_id, &open, None).await?;
        match op(&session, args).await {
            Err(DriverError::ConnectionLost { .. }) => {
                let session = self.replace_connection(session_id, &open, &session).await?;
                Ok(op(&session, args).await?)
            }
            other => Ok(other?),
        }
    }

    pub(super) fn count_statements(&self, session_id: &str, open: &OpenSession, count: u64) {
        let in_transaction = open.link.current().snapshot().in_transaction;
        open.transaction.ran(count, in_transaction);
        self.emit_transaction(session_id, open);
    }

    /// In manual commit mode, opens a transaction on `session` unless one is open. The caller holds the
    /// statement lock.
    pub(super) async fn begin_if_manual(
        &self,
        session_id: &str,
        open: &OpenSession,
        session: &WatchedSession,
    ) -> Result<(), SessionError> {
        if !open.transaction.is_manual() || session.snapshot().in_transaction {
            return Ok(());
        }
        session.execute(transaction::BEGIN, &[], &NoRows).await?;
        open.transaction.ended();
        self.emit_transaction(session_id, open);
        Ok(())
    }

    pub(super) fn emit_transaction(
        &self,
        session_id: &str,
        open: &OpenSession,
    ) -> TransactionState {
        let state = open.transaction_state();
        if let Some(listener) = &self.transaction_listener {
            listener(TransactionEvent {
                session_id: session_id.to_owned(),
                state: state.clone(),
            });
        }
        state
    }

    /// [`SessionPool::reserve`], then the check for a lost transaction nobody heard about.
    pub(super) async fn reserve_for_statement(
        &self,
        session_id: &str,
    ) -> Result<Reserved, SessionError> {
        let reserved = self.reserve(session_id).await?;
        if reserved.open.link.take_transaction_lost() {
            return Err(SessionError::ConnectionReset(ConnectionReset {
                statement_may_have_run: false,
                transaction_lost: true,
                reconnect_error: None,
                cause: "it was replaced while idle".into(),
            }));
        }
        Ok(reserved)
    }

    /// Takes the session's statement lock and a connection that is, as far as can be told, alive.
    pub(super) async fn reserve(&self, session_id: &str) -> Result<Reserved, SessionError> {
        let open = self.session(session_id)?;
        // A paused statement holds the lock: it ends first, keeping the rows it buffered.
        close_cursor(&open);
        let guard = Arc::clone(&open.exclusive).lock_owned().await;
        let session = self
            .ready(session_id, &open, Some(self.idle_check_after))
            .await?;
        Ok(Reserved {
            open,
            session,
            guard,
        })
    }

    /// The session's connection, replaced first when it is known lost or, after `ping_after` unused,
    /// fails a ping. Only callers that hold the statement lock may ask for a ping.
    async fn ready(
        &self,
        session_id: &str,
        open: &OpenSession,
        ping_after: Option<Duration>,
    ) -> Result<Arc<WatchedSession>, SessionError> {
        let current = open.link.current();
        let should_ping = ping_after.is_some_and(|after| current.idle_for() >= after);
        if !current.is_lost() && should_ping {
            log_ping_failure(session_id, current.ping().await);
        }
        if !current.is_lost() {
            return Ok(current);
        }
        self.replace_connection(session_id, open, &current).await
    }

    /// Replaces the lost connection `lost` with a new one: same saved config, the database and time zone
    /// it was in. If another caller already replaced it, returns that one.
    pub(super) async fn replace_connection(
        &self,
        session_id: &str,
        open: &OpenSession,
        lost: &Arc<WatchedSession>,
    ) -> Result<Arc<WatchedSession>, SessionError> {
        let _reconnecting = open.link.reconnecting.lock().await;
        let current = open.link.current();
        if !Arc::ptr_eq(&current, lost) && !current.is_lost() {
            return Ok(current);
        }
        let snapshot = current.snapshot();
        if snapshot.in_transaction {
            open.link.mark_transaction_lost();
        }
        open.link.set_status(ConnectionStatus::Reconnecting);
        self.emit(ConnectionEvent::Reconnecting {
            session_id: session_id.to_owned(),
        });
        match self
            .connector
            .connect_replacement(&open.config, open.login.as_deref(), &snapshot)
            .await
        {
            Ok(session) => {
                let session = Arc::new(session);
                open.link.replace(Arc::clone(&session));
                open.link.set_status(ConnectionStatus::Connected);
                if snapshot.in_transaction {
                    open.transaction.ended();
                    self.emit_transaction(session_id, open);
                }
                log::info!("{session_id} reconnected after its connection was lost");
                self.emit(ConnectionEvent::Reconnected {
                    session_id: session_id.to_owned(),
                    transaction_lost: snapshot.in_transaction,
                });
                Ok(session)
            }
            Err(error) => {
                open.link.set_status(ConnectionStatus::Lost);
                log::warn!("{session_id} could not reconnect: {error}");
                self.emit(ConnectionEvent::ReconnectFailed {
                    session_id: session_id.to_owned(),
                    message: error.to_string(),
                });
                Err(error)
            }
        }
    }

    /// The connection was lost under a statement of `reserved`: replace it now, so the session is ready
    /// for the user's next try, and build the error that says what happened.
    pub(super) async fn after_lost(
        &self,
        session_id: &str,
        reserved: &Reserved,
        cause: String,
        statement_may_have_run: bool,
    ) -> SessionError {
        let reconnect_error = self
            .replace_connection(session_id, &reserved.open, &reserved.session)
            .await
            .err()
            .map(|error| error.to_string());
        SessionError::ConnectionReset(ConnectionReset {
            statement_may_have_run,
            transaction_lost: reserved.open.link.take_transaction_lost(),
            reconnect_error,
            cause,
        })
    }

    fn emit(&self, event: ConnectionEvent) {
        if let Some(listener) = &self.listener {
            listener(event);
        }
    }

    /// A copy of the session's handles, so the map lock is released before anything is awaited.
    pub(super) fn session(&self, session_id: &str) -> Result<OpenSession, SessionError> {
        self.lock_sessions()
            .get(session_id)
            .cloned()
            .ok_or_else(|| SessionError::SessionNotFound {
                session_id: session_id.to_owned(),
            })
    }

    /// The map is only ever replaced entry by entry, so a panic elsewhere leaves it consistent.
    fn lock_sessions(&self) -> MutexGuard<'_, HashMap<String, OpenSession>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What opens the sessions' connections, for a connection of its own beside a session.
    pub(super) fn connector(&self) -> &SessionConnector {
        &self.connector
    }

    /// Runs `keep` while `session_id` is open, under the sessions lock, so a close cannot slip in between and
    /// leak what `keep` stores for the session.
    pub(super) fn while_open<T>(
        &self,
        session_id: &str,
        keep: impl FnOnce() -> T,
    ) -> Result<T, SessionError> {
        let sessions = self.lock_sessions();
        if !sessions.contains_key(session_id) {
            return Err(SessionError::SessionNotFound {
                session_id: session_id.to_owned(),
            });
        }
        Ok(keep())
    }

    /// Frees what the other session services keep for a session that closed or moved to another database.
    async fn release_resources(&self, session_id: &str) {
        for resource in &self.resources {
            resource.release(session_id).await;
        }
    }
}

/// Transaction control returns no rows; anything a driver sends anyway is dropped.
pub(super) struct NoRows;

impl BatchSink for NoRows {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, _rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        Ok(SinkFlow::Continue)
    }
}

/// A ping that failed for another reason than a lost connection (a server error) leaves the session as it
/// is; only the loss itself matters here, and the watched session already recorded it.
fn log_ping_failure(session_id: &str, result: Result<(), DriverError>) {
    match result {
        Ok(()) | Err(DriverError::ConnectionLost { .. }) => {}
        Err(error) => log::warn!("ping on {session_id} failed: {error}"),
    }
}

/// Closing must succeed even when the server is unreachable, so a failed cancel is only logged.
pub(super) async fn cancel_quietly(session_id: &str, session: &dyn Session) {
    if let Err(error) = session.cancel().await {
        log::warn!("cancel on closing {session_id} failed: {error}");
    }
}

/// Ends the session's paused statement, if any; the rows it buffered stay in its result.
pub(super) fn close_cursor(open: &OpenSession) {
    let cursor = open
        .cursor
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(cursor) = cursor {
        cursor.remote.send(CursorCommand::Close);
    }
}
