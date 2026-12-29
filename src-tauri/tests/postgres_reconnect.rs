//! Reconnecting a session whose connection the server dropped, against a real PostgreSQL on
//! `localhost:54329` (user, password and database `oxbow`, a superuser, so it can terminate its own
//! backends). Run with the server up:
//!
//! `cargo test --all-features --test postgres_reconnect -- --ignored`

#![cfg(feature = "contract-tests")]

use oxbow_lib::drivers::BatchSink;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use oxbow_lib::connections::ConnectionService;
use oxbow_lib::connections::ConnectionStore;
use oxbow_lib::domain::{Cell, ConnectionConfig, DriverError, EngineKind, TlsMode};
use oxbow_lib::drivers::DriverRegistry;
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::secrets::{InMemorySecretStore, SecretStore};
use oxbow_lib::sessions::{
    ConnectionEvent, IDLE_CHECK_AFTER, PageRequest, SessionError, SessionServices, TableTarget,
};

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-pg".into(),
        name: "Integration PostgreSQL".into(),
        engine: EngineKind::Postgres,
        host: "localhost".into(),
        port: 54329,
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

struct Fixture {
    _dir: tempfile::TempDir,
    events: Arc<Mutex<Vec<ConnectionEvent>>>,
    service: SessionServices,
}

impl Fixture {
    fn new(idle_check_after: Duration) -> Self {
        Self::with_query_timeout(idle_check_after, None)
    }

    fn with_query_timeout(idle_check_after: Duration, query_timeout_seconds: Option<u32>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let connections = Arc::new(ConnectionStore::new(dir.path().join("connections.json")));
        let secrets = Arc::new(InMemorySecretStore::new());
        ConnectionService::new(&connections, &*secrets)
            .save_connection(
                ConnectionConfig {
                    query_timeout_seconds,
                    ..config()
                },
                Some("oxbow"),
                None,
            )
            .unwrap();
        let mut registry = DriverRegistry::default();
        registry.register(Arc::new(PostgresConnector::new()));
        let events = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&events);
        let service = SessionServices::builder(
            Arc::new(registry),
            connections,
            secrets as Arc<dyn SecretStore>,
        )
        .with_idle_check_after(idle_check_after)
        .with_connection_listener(Arc::new(move |event| recorded.lock().unwrap().push(event)))
        .build();
        Self {
            _dir: dir,
            events,
            service,
        }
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

    async fn value(&self, session_id: &str, sql: &str) -> Cell {
        let rows = self
            .run(session_id, sql)
            .await
            .unwrap_or_else(|error| panic!("{sql} failed: {error}"));
        rows[0][0].clone()
    }

    /// Terminates the backend of `session_id` from another session, and waits until the server is done.
    async fn kill(&self, session_id: &str) {
        let Cell::Int(pid) = self.value(session_id, "SELECT pg_backend_pid()").await else {
            panic!("pg_backend_pid() is not an integer");
        };
        let killer = self.service.pool.open("it-pg").await.unwrap();
        self.value(
            &killer,
            &format!("SELECT pg_terminate_backend({pid}, 5000)"),
        )
        .await;
        self.service.pool.close(&killer).await.unwrap();
        // The terminated backend's FATAL message reaches the client's connection task asynchronously.
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    fn events(&self) -> Vec<ConnectionEvent> {
        self.events.lock().unwrap().clone()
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

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_terminated_backend_is_replaced_before_the_next_statement() {
    let fx = Fixture::new(IDLE_CHECK_AFTER);
    let session = fx.service.pool.open("it-pg").await.unwrap();
    let old_pid = fx.value(&session, "SELECT pg_backend_pid()").await;
    fx.kill(&session).await;

    let new_pid = fx.value(&session, "SELECT pg_backend_pid()").await;

    assert_ne!(new_pid, old_pid);
    assert!(fx.events().contains(&ConnectionEvent::Reconnected {
        session_id: session,
        transaction_lost: false
    }));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn the_new_connection_keeps_the_session_time_zone() {
    let fx = Fixture::new(IDLE_CHECK_AFTER);
    let session = fx.service.pool.open("it-pg").await.unwrap();
    fx.run(&session, "SET TIME ZONE 'Asia/Kolkata'")
        .await
        .unwrap();
    fx.kill(&session).await;

    let zone = fx.value(&session, "SHOW TimeZone").await;

    assert_eq!(zone, Cell::Text("Asia/Kolkata".into()));
    assert_eq!(
        fx.service.pool.time_zone(&session).unwrap().as_deref(),
        Some("Asia/Kolkata")
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn the_new_connection_keeps_the_switched_database() {
    let fx = Fixture::new(IDLE_CHECK_AFTER);
    let first = fx.service.pool.open("it-pg").await.unwrap();
    let session = fx
        .service
        .pool
        .switch_database(&first, "postgres")
        .await
        .unwrap();
    fx.kill(&session).await;

    let database = fx.value(&session, "SELECT current_database()").await;

    assert_eq!(database, Cell::Text("postgres".into()));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_lost_transaction_fails_the_next_statement_once() {
    let fx = Fixture::new(IDLE_CHECK_AFTER);
    let session = fx.service.pool.open("it-pg").await.unwrap();
    fx.run(&session, "BEGIN").await.unwrap();
    fx.kill(&session).await;

    let error = fx.run(&session, "SELECT 1").await.err();

    assert!(
        matches!(&error, Some(SessionError::ConnectionReset(reset)) if reset.transaction_lost && !reset.statement_may_have_run),
        "{error:?}"
    );
    assert_eq!(fx.value(&session, "SELECT 1").await, Cell::Int(1));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_statement_whose_backend_is_terminated_while_it_runs_is_not_run_again() {
    let fx = Fixture::new(IDLE_CHECK_AFTER);
    let session = fx.service.pool.open("it-pg").await.unwrap();
    let Cell::Int(pid) = fx.value(&session, "SELECT pg_backend_pid()").await else {
        panic!("pg_backend_pid() is not an integer");
    };
    let killer = fx.service.pool.open("it-pg").await.unwrap();

    let (slow, _) = tokio::join!(fx.run(&session, "SELECT pg_sleep(5)"), async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        fx.value(&killer, &format!("SELECT pg_terminate_backend({pid})"))
            .await
    });

    assert!(
        matches!(&slow, Err(SessionError::ConnectionReset(reset)) if reset.statement_may_have_run && reset.reconnect_error.is_none()),
        "{slow:?}"
    );
    assert_eq!(fx.value(&session, "SELECT 1").await, Cell::Int(1));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_browse_after_a_terminated_backend_reads_the_page() {
    let fx = Fixture::new(IDLE_CHECK_AFTER);
    let session = fx.service.pool.open("it-pg").await.unwrap();
    fx.kill(&session).await;
    let sink = RecordingSink::default();

    let result = fx
        .service
        .tables
        .browse_table(
            &session,
            TableTarget {
                schema: "pg_catalog",
                table: "pg_am",
                view: &Default::default(),
            },
            PageRequest {
                offset: 0,
                page_size: None,
                cursor: None,
            },
            &sink,
        )
        .await
        .unwrap();

    assert!(result.summary.rows_returned > 0);
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn the_query_timeout_applies_again_on_the_new_connection() {
    let fx = Fixture::with_query_timeout(IDLE_CHECK_AFTER, Some(1));
    let session = fx.service.pool.open("it-pg").await.unwrap();
    let timed_out = |result: Result<_, SessionError>| {
        matches!(
            result,
            Err(SessionError::Driver(DriverError::TimedOut { seconds: 1 }))
        )
    };
    assert!(timed_out(fx.run(&session, "SELECT pg_sleep(30)").await));

    fx.kill(&session).await;
    // A connection the driver has not noticed is gone fails this statement; the session is replaced after.
    let _ = fx.run(&session, "SELECT 1").await;

    assert!(timed_out(fx.run(&session, "SELECT pg_sleep(30)").await));
    assert!(
        fx.events()
            .iter()
            .any(|event| matches!(event, ConnectionEvent::Reconnected { .. }))
    );
}
