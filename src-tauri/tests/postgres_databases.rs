//! Listing the server's databases and switching a session to another one, against a real PostgreSQL on
//! `localhost:54329` (user, password and database `oxbow`; the `oxbow` role is a superuser, so the tests create
//! their own databases and role). Run with the server up:
//!
//! `cargo test --all-features --test postgres_databases -- --ignored`

#![cfg(feature = "contract-tests")]

use oxbow_lib::drivers::BatchSink;

use std::sync::Arc;

use oxbow_lib::connections::ConnectionService;
use oxbow_lib::connections::ConnectionStore;
use oxbow_lib::domain::{Cell, ConnectionConfig, DatabaseInfo, EngineKind, TlsMode};
use oxbow_lib::drivers::DriverRegistry;
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::secrets::{InMemorySecretStore, SecretStore};
use oxbow_lib::sessions::{SessionError, SessionServices};
use tokio::sync::OnceCell;

const PASSWORD: &str = "oxbow";
const SECOND_DB: &str = "switch_it";
const LOCKED_DB: &str = "switch_it_locked";
const LIMITED_ROLE: &str = "switch_it_role";

fn config(id: &str, user: &str) -> ConnectionConfig {
    ConnectionConfig {
        id: id.into(),
        name: "Integration PostgreSQL".into(),
        engine: EngineKind::Postgres,
        host: "localhost".into(),
        port: 54329,
        user: user.into(),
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

struct Fixture {
    _dir: tempfile::TempDir,
    connections: Arc<ConnectionStore>,
    service: SessionServices,
}

impl Fixture {
    /// A service with the saved connection `it-pg` (as `user` with `password`).
    fn new(user: &str, password: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let connections = Arc::new(ConnectionStore::new(dir.path().join("connections.json")));
        let secrets = Arc::new(InMemorySecretStore::new());
        let mut registry = DriverRegistry::default();
        registry.register(Arc::new(PostgresConnector::new()));
        ConnectionService::new(&connections, &*secrets)
            .save_connection(config("it-pg", user), Some(password), None)
            .unwrap();
        let service = SessionServices::builder(
            Arc::new(registry),
            Arc::clone(&connections),
            secrets as Arc<dyn SecretStore>,
        )
        .build();
        Self {
            _dir: dir,
            connections,
            service,
        }
    }

    async fn rows(&self, session_id: &str, sql: &str) -> Vec<Vec<Cell>> {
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
            .await
            .unwrap_or_else(|error| panic!("{sql} failed: {error}"));
        sink.events()
            .into_iter()
            .flat_map(|event| match event {
                SinkEvent::Rows(rows) => rows,
                SinkEvent::Columns(_) => Vec::new(),
            })
            .collect()
    }

    async fn current_database(&self, session_id: &str) -> String {
        match &self.rows(session_id, "SELECT current_database()").await[0][0] {
            Cell::Text(name) => name.clone(),
            other => panic!("unexpected cell {other:?}"),
        }
    }
}

/// Recreates the databases and the limited role the tests use. `SECOND_DB` holds a table `only_here`;
/// `LOCKED_DB` refuses connections from everyone but its owner and superusers.
async fn prepare_server() {
    static PREPARED: OnceCell<()> = OnceCell::const_new();
    PREPARED.get_or_init(recreate_server_state).await;
}

async fn recreate_server_state() {
    let fx = Fixture::new("oxbow", PASSWORD);
    let admin = fx.service.pool.open("it-pg").await.unwrap();
    for sql in [
        format!("DROP DATABASE IF EXISTS {SECOND_DB} WITH (FORCE)"),
        format!("DROP DATABASE IF EXISTS {LOCKED_DB} WITH (FORCE)"),
        format!("DROP ROLE IF EXISTS {LIMITED_ROLE}"),
        format!("CREATE DATABASE {SECOND_DB}"),
        format!("CREATE DATABASE {LOCKED_DB}"),
        format!("REVOKE CONNECT ON DATABASE {LOCKED_DB} FROM PUBLIC"),
        format!("CREATE ROLE {LIMITED_ROLE} LOGIN PASSWORD 'limited'"),
    ] {
        fx.rows(&admin, &sql).await;
    }
    let second = fx
        .service
        .pool
        .switch_database(&admin, SECOND_DB)
        .await
        .unwrap();
    fx.rows(
        &second,
        "CREATE TABLE only_here (id int PRIMARY KEY, label text)",
    )
    .await;
    fx.rows(&second, "INSERT INTO only_here VALUES (1, 'second')")
        .await;
    fx.service.pool.close(&second).await.unwrap();
}

fn names(databases: &[DatabaseInfo]) -> Vec<&str> {
    databases.iter().map(|db| db.name.as_str()).collect()
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn the_server_listing_skips_templates_and_flags_the_current_database() {
    prepare_server().await;
    let fx = Fixture::new("oxbow", PASSWORD);
    let session = fx.service.pool.open("it-pg").await.unwrap();

    let databases = fx.service.catalog.list_databases(&session).await.unwrap();

    let names = names(&databases);
    assert!(names.contains(&"oxbow") && names.contains(&SECOND_DB));
    assert!(!names.iter().any(|name| name.starts_with("template")));
    let current: Vec<&str> = databases
        .iter()
        .filter(|db| db.is_current)
        .map(|db| db.name.as_str())
        .collect();
    assert_eq!(current, ["oxbow"]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn the_listing_only_has_databases_the_user_can_connect_to() {
    prepare_server().await;
    let fx = Fixture::new(LIMITED_ROLE, "limited");
    let session = fx.service.pool.open("it-pg").await.unwrap();

    let databases = fx.service.catalog.list_databases(&session).await.unwrap();

    let names = names(&databases);
    assert!(names.contains(&"oxbow"));
    assert!(!names.contains(&LOCKED_DB));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn switching_queries_the_new_database_and_closes_the_old_session() {
    prepare_server().await;
    let fx = Fixture::new("oxbow", PASSWORD);
    let old = fx.service.pool.open("it-pg").await.unwrap();
    assert_eq!(fx.current_database(&old).await, "oxbow");

    let new = fx
        .service
        .pool
        .switch_database(&old, SECOND_DB)
        .await
        .unwrap();

    assert_eq!(fx.current_database(&new).await, SECOND_DB);
    assert_eq!(
        fx.rows(&new, "SELECT label FROM only_here").await,
        [[Cell::Text("second".into())]]
    );
    let old_run = fx
        .service
        .runner
        .run(
            &old,
            "SELECT 1",
            &[],
            None,
            Arc::new(RecordingSink::default()),
            Arc::new(|_| {}),
        )
        .await;
    assert!(matches!(old_run, Err(SessionError::SessionNotFound { .. })));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn after_switching_the_listing_and_the_schema_follow_the_new_database() {
    prepare_server().await;
    let fx = Fixture::new("oxbow", PASSWORD);
    let old = fx.service.pool.open("it-pg").await.unwrap();
    let new = fx
        .service
        .pool
        .switch_database(&old, SECOND_DB)
        .await
        .unwrap();

    let databases = fx.service.catalog.list_databases(&new).await.unwrap();
    let schema = fx.service.catalog.schema(&new).await.unwrap();

    let current: Vec<&str> = databases
        .iter()
        .filter(|db| db.is_current)
        .map(|db| db.name.as_str())
        .collect();
    assert_eq!(current, [SECOND_DB]);
    let public = schema.schemas.iter().find(|s| s.name == "public").unwrap();
    assert_eq!(public.tables[0].name, "only_here");
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn switching_does_not_change_the_saved_connection() {
    prepare_server().await;
    let fx = Fixture::new("oxbow", PASSWORD);
    let old = fx.service.pool.open("it-pg").await.unwrap();

    fx.service
        .pool
        .switch_database(&old, SECOND_DB)
        .await
        .unwrap();

    let saved = fx.connections.get("it-pg").unwrap().unwrap();
    assert_eq!(saved.database.as_deref(), Some("oxbow"));
    let reopened = fx.service.pool.open("it-pg").await.unwrap();
    assert_eq!(fx.current_database(&reopened).await, "oxbow");
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn switching_to_a_database_that_does_not_exist_keeps_the_old_session() {
    let fx = Fixture::new("oxbow", PASSWORD);
    let old = fx.service.pool.open("it-pg").await.unwrap();

    let result = fx
        .service
        .pool
        .switch_database(&old, "switch_it_nope")
        .await;

    assert!(matches!(result, Err(SessionError::Driver(_))));
    assert_eq!(fx.current_database(&old).await, "oxbow");
}
