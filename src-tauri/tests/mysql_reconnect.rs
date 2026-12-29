//! Reconnecting a session whose connection the server dropped, against a real MySQL on `localhost:33069`
//! (user, password and database `oxbow`; a user may `KILL` its own connections). Run with the server up:
//!
//! `cargo test --all-features --test mysql_reconnect -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

use oxbow_lib::drivers::BatchSink;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use oxbow_lib::connections::ConnectionService;
use oxbow_lib::connections::ConnectionStore;
use oxbow_lib::domain::{Cell, ConnectionConfig, DriverError, TlsMode};
use oxbow_lib::drivers::DriverRegistry;
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::secrets::{InMemorySecretStore, SecretStore};
use oxbow_lib::sessions::{
    ConnectionEvent, IDLE_CHECK_AFTER, PageRequest, SessionError, SessionServices, TableTarget,
};

/// A `SELECT` that would run for hours.
const BUSY: &str = "WITH d(n) AS (SELECT 0 UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4 \
     UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9) \
     SELECT COUNT(*) FROM d a, d b, d c, d e, d f, d g, d h, d i, d j, d k";

const CONNECTION_ID: &str = "SELECT CAST(CONNECTION_ID() AS SIGNED)";

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-my".into(),
        name: "Integration MySQL".into(),
        engine: mysql_target::engine(),
        host: "localhost".into(),
        port: mysql_target::port(),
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
        registry.register(Arc::new(mysql_target::connector()));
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

    async fn connection_id(&self, session_id: &str) -> i64 {
        let Cell::Int(id) = self.value(session_id, CONNECTION_ID).await else {
            panic!("CONNECTION_ID() is not an integer");
        };
        id
    }

    /// `KILL`s the connection of `session_id` from another session.
    async fn kill(&self, session_id: &str) {
        let id = self.connection_id(session_id).await;
        let killer = self.service.pool.open("it-my").await.unwrap();
        self.run(&killer, &format!("KILL {id}")).await.unwrap();
        self.service.pool.close(&killer).await.unwrap();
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
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_killed_connection_fails_the_next_statement_and_the_one_after_runs() {
    let fx = Fixture::new(IDLE_CHECK_AFTER);
    let session = fx.service.pool.open("it-my").await.unwrap();
    let old_id = fx.connection_id(&session).await;
    fx.kill(&session).await;

    // mysql_async only sees the closed socket when it uses it, and the session was used moments ago, so
    // there is no ping: the statement is sent and fails.
    let error = fx.run(&session, "SELECT 1").await.err();

    assert!(
        matches!(&error, Some(SessionError::ConnectionReset(reset)) if reset.reconnect_error.is_none()),
        "{error:?}"
    );
    assert_ne!(fx.connection_id(&session).await, old_id);
    assert!(fx.events().contains(&ConnectionEvent::Reconnected {
        session_id: session,
        transaction_lost: false
    }));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn an_idle_killed_connection_is_replaced_before_the_statement_is_sent() {
    let fx = Fixture::new(Duration::ZERO);
    let session = fx.service.pool.open("it-my").await.unwrap();
    let old_id = fx.connection_id(&session).await;
    fx.kill(&session).await;

    let new_id = fx.connection_id(&session).await;

    assert_ne!(new_id, old_id);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_new_connection_keeps_the_database_and_the_time_zone() {
    let fx = Fixture::new(Duration::ZERO);
    let session = fx.service.pool.open("it-my").await.unwrap();
    fx.run(&session, "USE information_schema").await.unwrap();
    fx.run(&session, "SET time_zone = '+05:30'").await.unwrap();
    fx.kill(&session).await;

    let rows = fx
        .run(&session, "SELECT DATABASE(), @@session.time_zone")
        .await
        .unwrap();

    assert_eq!(
        rows,
        [vec![
            Cell::Text("information_schema".into()),
            Cell::Text("+05:30".into())
        ]]
    );
    assert_eq!(
        fx.service.pool.time_zone(&session).unwrap().as_deref(),
        Some("+05:30")
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_lost_transaction_is_reported_before_the_next_statement_runs() {
    let fx = Fixture::new(Duration::ZERO);
    let session = fx.service.pool.open("it-my").await.unwrap();
    fx.run(&session, "START TRANSACTION").await.unwrap();
    fx.run(&session, "SELECT 1").await.unwrap();
    fx.kill(&session).await;

    let error = fx.run(&session, "SELECT 1").await.err();

    assert!(
        matches!(&error, Some(SessionError::ConnectionReset(reset)) if reset.transaction_lost && !reset.statement_may_have_run),
        "{error:?}"
    );
    assert_eq!(fx.value(&session, "SELECT 1").await, Cell::Int(1));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_statement_killed_while_it_runs_is_not_run_again() {
    let fx = Fixture::new(IDLE_CHECK_AFTER);
    let session = fx.service.pool.open("it-my").await.unwrap();
    let id = fx.connection_id(&session).await;
    let killer = fx.service.pool.open("it-my").await.unwrap();

    let (slow, _) = tokio::join!(fx.run(&session, "SELECT SLEEP(5)"), async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        fx.run(&killer, &format!("KILL {id}")).await.unwrap();
    });

    assert!(
        matches!(&slow, Err(SessionError::ConnectionReset(reset)) if reset.statement_may_have_run && reset.reconnect_error.is_none()),
        "{slow:?}"
    );
    assert_eq!(fx.value(&session, "SELECT 1").await, Cell::Int(1));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_browse_on_a_killed_connection_runs_once_more() {
    let fx = Fixture::new(IDLE_CHECK_AFTER);
    let session = fx.service.pool.open("it-my").await.unwrap();
    fx.kill(&session).await;
    let sink = RecordingSink::default();

    let result = fx
        .service
        .tables
        .browse_table(
            &session,
            TableTarget {
                schema: "information_schema",
                table: "CHARACTER_SETS",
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
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_query_timeout_applies_again_on_the_new_connection() {
    let fx = Fixture::with_query_timeout(IDLE_CHECK_AFTER, Some(1));
    let session = fx.service.pool.open("it-my").await.unwrap();
    let timed_out = |result: Result<_, SessionError>| {
        matches!(
            result,
            Err(SessionError::Driver(DriverError::TimedOut { seconds: 1 }))
        )
    };
    assert!(timed_out(fx.run(&session, BUSY).await));

    fx.kill(&session).await;
    // A connection the driver has not noticed is gone fails this statement; the session is replaced after.
    let _ = fx.run(&session, "SELECT 1").await;

    assert!(timed_out(fx.run(&session, BUSY).await));
    assert!(
        fx.events()
            .iter()
            .any(|event| matches!(event, ConnectionEvent::Reconnected { .. }))
    );
}
