//! Building the session services together, so they share one pool of sessions and release what they keep
//! for a session when it closes.

use std::sync::Arc;
use std::time::Duration;

use crate::connections::ConnectionStore;
use crate::drivers::DriverRegistry;
use crate::secrets::SecretStore;
use crate::tunnel::KnownHosts;

use super::catalog_reader::CatalogReader;
use super::connector::SessionConnector;
use super::cursor::CURSOR_IDLE_LIMIT;
use super::live_session::ConnectionListener;
use super::memory_budget::RESULT_MEMORY_BUDGET;
use super::pool::{IDLE_CHECK_AFTER, SessionPool, SessionResource};
use super::query_run::RESULT_ROW_CAP;
use super::result_store::ResultStore;
use super::runner::StatementRunner;
use super::running_counts::RunningCounts;
use super::table_reader::TableReader;
use super::transaction::TransactionListener;
use super::transaction_control::TransactionControl;

/// The session services, each depending only on the pool and what it keeps itself. Callers take the ones
/// they use.
pub struct SessionServices {
    pub connector: Arc<SessionConnector>,
    pub pool: Arc<SessionPool>,
    pub runner: Arc<StatementRunner>,
    pub tables: Arc<TableReader>,
    pub catalog: Arc<CatalogReader>,
    pub transactions: Arc<TransactionControl>,
}

impl SessionServices {
    pub fn builder(
        registry: Arc<DriverRegistry>,
        connections: Arc<ConnectionStore>,
        secrets: Arc<dyn SecretStore>,
    ) -> SessionServicesBuilder {
        SessionServicesBuilder {
            registry,
            connections,
            secrets,
            known_hosts: Arc::default(),
            listener: None,
            transaction_listener: None,
            result_cap: RESULT_ROW_CAP,
            result_memory_budget: RESULT_MEMORY_BUDGET,
            cursor_idle_limit: CURSOR_IDLE_LIMIT,
            idle_check_after: IDLE_CHECK_AFTER,
        }
    }
}

/// The settings of [`SessionServices`], with the app's defaults until changed.
pub struct SessionServicesBuilder {
    registry: Arc<DriverRegistry>,
    connections: Arc<ConnectionStore>,
    secrets: Arc<dyn SecretStore>,
    known_hosts: Arc<KnownHosts>,
    listener: Option<ConnectionListener>,
    transaction_listener: Option<TransactionListener>,
    result_cap: usize,
    result_memory_budget: u64,
    cursor_idle_limit: Duration,
    idle_check_after: Duration,
}

impl SessionServicesBuilder {
    /// The most rows one result buffers; tests and tools lower it from `RESULT_ROW_CAP`.
    pub fn with_result_cap(mut self, cap: usize) -> Self {
        self.result_cap = cap;
        self
    }

    /// The bytes of rows all buffered results may hold together; tests lower it from
    /// `RESULT_MEMORY_BUDGET`.
    pub fn with_result_memory_budget(mut self, bytes: u64) -> Self {
        self.result_memory_budget = bytes;
        self
    }

    /// How long a paused statement waits for a fetch before it closes itself; tests shorten it.
    pub fn with_cursor_idle_limit(mut self, limit: Duration) -> Self {
        self.cursor_idle_limit = limit;
        self
    }

    /// How long a connection may sit unused before it is pinged ahead of the next statement; tests set
    /// it to zero to ping every time.
    pub fn with_idle_check_after(mut self, idle: Duration) -> Self {
        self.idle_check_after = idle;
        self
    }

    /// The SSH host keys to trust for tunnels. Without it no host is known, so every tunnel fails with
    /// `sshUnknownHostKey`.
    pub fn with_known_hosts(mut self, known_hosts: Arc<KnownHosts>) -> Self {
        self.known_hosts = known_hosts;
        self
    }

    /// Who hears about lost connections and reconnects.
    pub fn with_connection_listener(mut self, listener: ConnectionListener) -> Self {
        self.listener = Some(listener);
        self
    }

    /// Who hears about changes to a session's transaction (see `sessions::transaction`).
    pub fn with_transaction_listener(mut self, listener: TransactionListener) -> Self {
        self.transaction_listener = Some(listener);
        self
    }

    pub fn build(self) -> SessionServices {
        let connector = Arc::new(SessionConnector::new(
            self.registry,
            self.connections,
            self.secrets,
            self.known_hosts,
        ));
        let results = Arc::new(ResultStore::with_memory_budget(self.result_memory_budget));
        let counts = Arc::new(RunningCounts::default());
        let resources: Vec<Arc<dyn SessionResource>> = vec![
            Arc::clone(&results) as Arc<dyn SessionResource>,
            Arc::clone(&counts) as Arc<dyn SessionResource>,
        ];
        let pool = Arc::new(SessionPool::new(
            Arc::clone(&connector),
            self.idle_check_after,
            self.listener,
            self.transaction_listener,
            resources,
        ));
        SessionServices {
            runner: Arc::new(StatementRunner::new(
                Arc::clone(&pool),
                results,
                self.result_cap,
                self.cursor_idle_limit,
            )),
            tables: Arc::new(TableReader::new(Arc::clone(&pool), counts)),
            catalog: Arc::new(CatalogReader::new(Arc::clone(&pool))),
            transactions: Arc::new(TransactionControl::new(Arc::clone(&pool))),
            connector,
            pool,
        }
    }
}
