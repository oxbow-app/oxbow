//! The fake-driver services every session test runs against, and the helpers they share.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::connections::{ConnectionService, ConnectionStore};
use crate::domain::{ConnectionConfig, EngineKind, TableView, TlsMode};
use crate::drivers::contract::RecordingSink;
use crate::drivers::fake::{FakeConnector, FakeServer};
use crate::drivers::{BatchSink, DriverRegistry};
use crate::secrets::InMemorySecretStore;
use crate::secrets::SecretStore;
use crate::sessions::*;

pub(super) fn config(id: &str) -> ConnectionConfig {
    ConnectionConfig {
        id: id.into(),
        name: "Local".into(),
        engine: EngineKind::Postgres,
        host: "localhost".into(),
        port: 5432,
        user: "app".into(),
        database: None,
        tls: TlsMode::default(),
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    }
}

pub(super) struct Fixture {
    pub(super) _dir: tempfile::TempDir,
    pub(super) connections: Arc<ConnectionStore>,
    pub(super) secrets: Arc<InMemorySecretStore>,
    pub(super) server: Arc<FakeServer>,
    pub(super) events: Arc<Mutex<Vec<ConnectionEvent>>>,
    pub(super) transactions: Arc<Mutex<Vec<TransactionEvent>>>,
    pub(super) engine: EngineKind,
    pub(super) connector: Arc<SessionConnector>,
    pub(super) pool: Arc<SessionPool>,
    pub(super) runner: Arc<StatementRunner>,
    pub(super) tables: Arc<TableReader>,
    pub(super) catalog: Arc<CatalogReader>,
    pub(super) transaction_control: Arc<TransactionControl>,
}

impl Fixture {
    pub(super) fn new() -> Self {
        Self::with_cap(RESULT_ROW_CAP)
    }

    pub(super) fn with_cap(cap: usize) -> Self {
        Self::build(cap, IDLE_CHECK_AFTER)
    }

    pub(super) fn build(cap: usize, idle_check_after: Duration) -> Self {
        Self::build_for(EngineKind::Postgres, cap, idle_check_after)
    }

    pub(super) fn for_engine(engine: EngineKind) -> Self {
        Self::build_for(engine, RESULT_ROW_CAP, IDLE_CHECK_AFTER)
    }

    pub(super) fn build_for(engine: EngineKind, cap: usize, idle_check_after: Duration) -> Self {
        Self::build_with(engine, |builder| {
            builder
                .with_result_cap(cap)
                .with_idle_check_after(idle_check_after)
        })
    }

    pub(super) fn build_with(
        engine: EngineKind,
        configure: impl FnOnce(SessionServicesBuilder) -> SessionServicesBuilder,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let connections = Arc::new(ConnectionStore::new(dir.path().join("connections.json")));
        let secrets = Arc::new(InMemorySecretStore::new());
        let mut registry = DriverRegistry::default();
        let connector = FakeConnector::new(engine);
        let server = connector.server();
        registry.register(Arc::new(connector));
        let events = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&events);
        let transactions = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&transactions);
        let builder = SessionServices::builder(
            Arc::new(registry),
            Arc::clone(&connections),
            Arc::clone(&secrets) as Arc<dyn SecretStore>,
        )
        .with_connection_listener(Arc::new(move |event| {
            recorded.lock().unwrap().push(event);
        }))
        .with_transaction_listener(Arc::new(move |event| {
            heard.lock().unwrap().push(event);
        }));
        let SessionServices {
            connector,
            pool,
            runner,
            tables,
            catalog,
            transactions: transaction_control,
        } = configure(builder).build();
        Self {
            _dir: dir,
            connections,
            secrets,
            server,
            events,
            transactions,
            engine,
            connector,
            pool,
            runner,
            tables,
            catalog,
            transaction_control,
        }
    }

    pub(super) fn events(&self) -> Vec<ConnectionEvent> {
        self.events.lock().unwrap().clone()
    }

    pub(super) async fn run(&self, session_id: &str, sql: &str) -> Result<RunResult, SessionError> {
        self.runner
            .run(
                session_id,
                sql,
                &[],
                None,
                Arc::new(RecordingSink::default()),
                Arc::new(|_| {}),
            )
            .await
    }

    pub(super) async fn browse(
        &self,
        session_id: &str,
        sink: &dyn BatchSink,
    ) -> Result<BrowseResult, SessionError> {
        self.tables
            .browse_table(
                session_id,
                TableTarget {
                    schema: "public",
                    table: "items",
                    view: &TableView::default(),
                },
                PageRequest {
                    offset: 0,
                    page_size: None,
                    cursor: None,
                },
                sink,
            )
            .await
    }

    pub(super) fn save(&self, id: &str, password: Option<&str>) {
        let config = ConnectionConfig {
            engine: self.engine,
            ..config(id)
        };
        ConnectionService::new(&self.connections, &*self.secrets)
            .save_connection(config, password, None)
            .unwrap();
    }

    pub(super) fn transaction(&self, session_id: &str) -> TransactionState {
        self.transaction_control
            .transaction_state(session_id)
            .unwrap()
    }
}

pub(super) async fn open_and_run(fx: &Fixture) -> (String, RunResult) {
    fx.save("c1", None);
    let session_id = fx.pool.open("c1").await.unwrap();
    let run = fx
        .runner
        .run(
            &session_id,
            "select * from items",
            &[],
            None,
            Arc::new(RecordingSink::default()),
            Arc::new(|_| {}),
        )
        .await
        .unwrap();
    (session_id, run)
}

pub(super) async fn open_session(fx: &Fixture) -> String {
    fx.save("c1", None);
    fx.pool.open("c1").await.unwrap()
}

pub(super) async fn open_read_only_session(fx: &Fixture) -> String {
    let read_only = ConnectionConfig {
        read_only: true,
        ..config("c1")
    };
    ConnectionService::new(&fx.connections, &*fx.secrets)
        .save_connection(read_only, None, None)
        .unwrap();
    fx.pool.open("c1").await.unwrap()
}
