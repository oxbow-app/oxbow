//! Manual commit mode on every engine: statements wait in one transaction for Commit or Roll Back, and what
//! shares the session (grid edits, row counts) works inside it. PostgreSQL on `localhost:54329` and MySQL on
//! `localhost:33069` come from `docker compose`; SQLite needs no server. Run with the servers up:
//!
//! `cargo test --all-features --test manual_commit -- --ignored`
//!
//! With `OXBOW_MYSQL_TARGET=mariadb` the MySQL tests run against MariaDB.

#![cfg(feature = "contract-tests")]

mod mysql_target;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use oxbow_lib::connections::{ConnectionService, ConnectionStore};
use oxbow_lib::domain::{Cell, ConnectionConfig, EngineKind, TableView, TlsMode};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::sqlite::SqliteConnector;
use oxbow_lib::drivers::{BatchSink, Connector, DriverRegistry};
use oxbow_lib::edits::{PendingChange, TableRef, apply_edits};
use oxbow_lib::secrets::{InMemorySecretStore, SecretStore};
use oxbow_lib::sessions::{
    SessionError, SessionServices, TableTarget, TransactionRefusal, TransactionState,
};

const TABLE: &str = "manual_commit_items";

/// The tests of one server share its table, so they take turns.
static SERVER_TURN: Mutex<()> = Mutex::new(());

struct Fixture {
    _dir: tempfile::TempDir,
    service: SessionServices,
    /// Where the table lives: `public`, the MySQL database, or `main`.
    schema: &'static str,
    _turn: Option<MutexGuard<'static, ()>>,
}

impl Fixture {
    fn new(config: ConnectionConfig, connector: Arc<dyn Connector>, schema: &'static str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let connections = Arc::new(ConnectionStore::new(dir.path().join("connections.json")));
        let secrets = Arc::new(InMemorySecretStore::new());
        let password = (config.engine != EngineKind::Sqlite).then_some("oxbow");
        ConnectionService::new(&connections, &*secrets)
            .save_connection(config, password, None)
            .unwrap();
        let mut registry = DriverRegistry::default();
        registry.register(connector);
        let service = SessionServices::builder(
            Arc::new(registry),
            connections,
            secrets as Arc<dyn SecretStore>,
        )
        .build();
        // A SQLite file is the test's own.
        let turn =
            (schema != "main").then(|| SERVER_TURN.lock().unwrap_or_else(PoisonError::into_inner));
        Self {
            _dir: dir,
            service,
            schema,
            _turn: turn,
        }
    }

    async fn open(&self) -> String {
        self.service.pool.open("it-manual-commit").await.unwrap()
    }

    async fn run(&self, session_id: &str, sql: &str) -> Result<Vec<Vec<Cell>>, SessionError> {
        let sink = Arc::new(RecordingSink::default());
        self.service
            .runner
            .run(
                session_id,
                sql,
                &[],
                None,
                Arc::clone(&sink) as Arc<dyn BatchSink>,
                Arc::new(|_| {}),
            )
            .await?;
        Ok(rows(&sink))
    }

    async fn ok(&self, session_id: &str, sql: &str) {
        if let Err(error) = self.run(session_id, sql).await {
            panic!("{sql} failed: {error}");
        }
    }

    /// The names in the table, in order, as `session_id` sees them.
    async fn names(&self, session_id: &str) -> Vec<Cell> {
        let sql = format!("SELECT name FROM {TABLE} ORDER BY id");
        self.run(session_id, &sql)
            .await
            .unwrap()
            .into_iter()
            .map(|row| row[0].clone())
            .collect()
    }

    /// A fresh table `(id, name)` holding row 1 `first`, committed.
    async fn with_table(&self) -> String {
        let session_id = self.open().await;
        self.ok(&session_id, &format!("DROP TABLE IF EXISTS {TABLE}"))
            .await;
        self.ok(
            &session_id,
            &format!("CREATE TABLE {TABLE} (id integer PRIMARY KEY, name varchar(40))"),
        )
        .await;
        self.ok(
            &session_id,
            &format!("INSERT INTO {TABLE} VALUES (1, 'first')"),
        )
        .await;
        session_id
    }

    fn state(&self, session_id: &str) -> TransactionState {
        self.service
            .transactions
            .transaction_state(session_id)
            .unwrap()
    }

    async fn count(&self, session_id: &str) -> u64 {
        self.service
            .tables
            .count_table_rows(
                session_id,
                "count",
                TableTarget {
                    schema: self.schema,
                    table: TABLE,
                    view: &TableView::default(),
                },
            )
            .await
            .unwrap()
    }

    async fn save_edits(&self, session_id: &str, changes: &[PendingChange]) -> bool {
        let exclusive = self
            .service
            .transactions
            .exclusive_for_changes(session_id)
            .await
            .unwrap();
        let table = TableRef {
            schema: Some(self.schema.into()),
            table: TABLE.into(),
        };
        let saved = apply_edits(&*exclusive.session, exclusive.engine, &table, changes)
            .await
            .is_ok();
        drop(exclusive);
        self.service
            .transactions
            .count_statements_of(session_id, if saved { 1 } else { 0 })
            .unwrap();
        saved
    }
}

fn rows(sink: &RecordingSink) -> Vec<Vec<Cell>> {
    sink.events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect()
}

fn text(value: &str) -> Cell {
    Cell::Text(value.into())
}

fn insert(id: i64, name: &str) -> PendingChange {
    PendingChange::Insert {
        values: vec![("id".into(), Cell::Int(id)), ("name".into(), text(name))],
    }
}

fn rename(id: i64, name: &str) -> PendingChange {
    PendingChange::Update {
        key: vec![("id".into(), Cell::Int(id))],
        set: vec![("name".into(), text(name))],
        defaults: Vec::new(),
    }
}

fn base_config(engine: EngineKind) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-manual-commit".into(),
        name: "Integration manual commit".into(),
        engine,
        host: "localhost".into(),
        port: 0,
        user: "oxbow".into(),
        database: Some("oxbow".into()),
        tls: TlsMode::Prefer,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    }
}

fn postgres() -> Fixture {
    let config = ConnectionConfig {
        port: 54329,
        ..base_config(EngineKind::Postgres)
    };
    Fixture::new(config, Arc::new(PostgresConnector::new()), "public")
}

fn mysql() -> Fixture {
    let config = ConnectionConfig {
        port: mysql_target::port(),
        ..base_config(mysql_target::engine())
    };
    Fixture::new(config, Arc::new(mysql_target::connector()), "oxbow")
}

/// The SQLite fixture and the file it keeps alive.
fn sqlite() -> (Fixture, tempfile::NamedTempFile) {
    let file = tempfile::NamedTempFile::new().unwrap();
    let config = ConnectionConfig {
        host: String::new(),
        user: String::new(),
        tls: TlsMode::Disable,
        database: Some(file.path().to_string_lossy().into_owned()),
        ..base_config(EngineKind::Sqlite)
    };
    (
        Fixture::new(config, Arc::new(SqliteConnector::new()), "main"),
        file,
    )
}

/// Statements wait for Commit or Roll Back, unseen by other sessions until committed.
async fn statements_wait_for_commit_or_rollback(fx: &Fixture) {
    let session = fx.with_table().await;
    let other = fx.open().await;
    fx.service
        .transactions
        .set_manual_commit(&session, true)
        .unwrap();

    fx.ok(
        &session,
        &format!("INSERT INTO {TABLE} VALUES (2, 'second')"),
    )
    .await;
    assert_eq!(fx.state(&session).statements, 1);
    assert_eq!(
        fx.names(&session).await,
        vec![text("first"), text("second")]
    );
    assert_eq!(fx.names(&other).await, vec![text("first")]);

    let rolled_back = fx.service.transactions.rollback(&session).await.unwrap();
    assert!(!rolled_back.open);
    assert_eq!(fx.names(&session).await, vec![text("first")]);

    fx.ok(
        &session,
        &format!("INSERT INTO {TABLE} VALUES (3, 'third')"),
    )
    .await;
    fx.service.transactions.commit(&session).await.unwrap();
    assert_eq!(fx.names(&other).await, vec![text("first"), text("third")]);
}

/// Grid edits saved in manual commit mode go under a savepoint of the open transaction: a failed save
/// undoes only itself, and Roll Back undoes the saved ones.
async fn grid_edits_go_under_a_savepoint(fx: &Fixture) {
    let session = fx.with_table().await;
    fx.service
        .transactions
        .set_manual_commit(&session, true)
        .unwrap();
    fx.ok(
        &session,
        &format!("UPDATE {TABLE} SET name = 'edited' WHERE id = 1"),
    )
    .await;

    assert!(fx.save_edits(&session, &[insert(2, "from grid")]).await);
    assert!(
        !fx.save_edits(&session, &[insert(3, "kept out"), rename(99, "nobody")])
            .await,
        "an update matching no row fails the save"
    );

    let state = fx.state(&session);
    assert!(state.open && !state.failed);
    assert_eq!(state.statements, 2);
    assert_eq!(
        fx.names(&session).await,
        vec![text("edited"), text("from grid")]
    );

    fx.service.transactions.rollback(&session).await.unwrap();
    assert_eq!(fx.names(&session).await, vec![text("first")]);
}

/// A row count inside the transaction counts its uncommitted rows, like the table's pages.
async fn a_row_count_sees_the_open_transaction(fx: &Fixture) {
    let session = fx.with_table().await;
    fx.service
        .transactions
        .set_manual_commit(&session, true)
        .unwrap();
    fx.ok(
        &session,
        &format!("INSERT INTO {TABLE} VALUES (2, 'second')"),
    )
    .await;

    assert_eq!(fx.count(&session).await, 2);
    let state = fx.state(&session);
    assert!(state.open && !state.failed);

    fx.service.transactions.rollback(&session).await.unwrap();
    assert_eq!(fx.count(&session).await, 1);
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn postgres_statements_wait_for_commit_or_rollback() {
    statements_wait_for_commit_or_rollback(&postgres()).await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn postgres_grid_edits_go_under_a_savepoint() {
    grid_edits_go_under_a_savepoint(&postgres()).await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn postgres_row_count_sees_the_open_transaction() {
    a_row_count_sees_the_open_transaction(&postgres()).await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn postgres_a_failed_statement_leaves_only_rollback() {
    let fx = postgres();
    let session = fx.with_table().await;
    fx.service
        .transactions
        .set_manual_commit(&session, true)
        .unwrap();
    fx.ok(
        &session,
        &format!("INSERT INTO {TABLE} VALUES (2, 'second')"),
    )
    .await;

    assert!(fx.run(&session, "SELECT 1 / 0").await.is_err());
    assert!(fx.state(&session).failed);
    assert!(matches!(
        fx.service.transactions.commit(&session).await,
        Err(SessionError::Transaction(
            TransactionRefusal::TransactionFailed
        ))
    ));

    let ended = fx.service.transactions.rollback(&session).await.unwrap();
    assert!(!ended.open && !ended.failed);
    assert_eq!(fx.names(&session).await, vec![text("first")]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn postgres_a_schema_change_stays_inside_the_transaction() {
    let fx = postgres();
    let session = fx.with_table().await;
    fx.service
        .transactions
        .set_manual_commit(&session, true)
        .unwrap();

    fx.ok(&session, "CREATE TABLE manual_commit_extra (id integer)")
        .await;
    fx.service.transactions.rollback(&session).await.unwrap();

    assert!(
        fx.run(&session, "SELECT * FROM manual_commit_extra")
            .await
            .is_err(),
        "the table was rolled back with the transaction"
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn mysql_statements_wait_for_commit_or_rollback() {
    statements_wait_for_commit_or_rollback(&mysql()).await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn mysql_grid_edits_go_under_a_savepoint() {
    grid_edits_go_under_a_savepoint(&mysql()).await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn mysql_row_count_sees_the_open_transaction() {
    a_row_count_sees_the_open_transaction(&mysql()).await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn mysql_a_schema_change_asks_before_it_commits_the_transaction() {
    let fx = mysql();
    let session = fx.with_table().await;
    let create = "CREATE TABLE manual_commit_extra (id integer)";
    fx.ok(&session, "DROP TABLE IF EXISTS manual_commit_extra")
        .await;
    fx.service
        .transactions
        .set_manual_commit(&session, true)
        .unwrap();
    fx.ok(
        &session,
        &format!("INSERT INTO {TABLE} VALUES (2, 'second')"),
    )
    .await;

    assert!(matches!(
        fx.run(&session, create).await,
        Err(SessionError::Transaction(
            TransactionRefusal::ImplicitCommit
        ))
    ));
    assert!(fx.state(&session).open, "nothing ran");

    fx.service
        .runner
        .run_allowing_implicit_commit(
            &session,
            create,
            &[],
            None,
            Arc::new(RecordingSink::default()),
            Arc::new(|_| {}),
        )
        .await
        .unwrap();
    assert!(!fx.state(&session).open, "the server committed it");
    fx.ok(&session, "DROP TABLE manual_commit_extra").await;
}

#[tokio::test]
async fn sqlite_statements_wait_for_commit_or_rollback() {
    let (fx, _file) = sqlite();
    statements_wait_for_commit_or_rollback(&fx).await;
}

#[tokio::test]
async fn sqlite_grid_edits_go_under_a_savepoint() {
    let (fx, _file) = sqlite();
    grid_edits_go_under_a_savepoint(&fx).await;
}

#[tokio::test]
async fn sqlite_row_count_sees_the_open_transaction() {
    let (fx, _file) = sqlite();
    a_row_count_sees_the_open_transaction(&fx).await;
}
