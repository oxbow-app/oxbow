//! The query timeout against the compose PostgreSQL: `statement_timeout` stops the statement on the server,
//! the error says "timed out" (not "cancelled"), and the session keeps working without a limit. Run with:
//!
//! `cargo test --all-features --test postgres_timeout -- --ignored`

#![cfg(feature = "contract-tests")]

use std::time::{Duration, Instant};

use oxbow_lib::domain::{Cell, ConnectionConfig, DriverError, EngineKind, TlsMode};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};

const ONE_SECOND: Option<Duration> = Some(Duration::from_secs(1));

async fn connect() -> Box<dyn Session> {
    let config = ConnectionConfig {
        id: "it-postgres-timeout".into(),
        name: "Integration PostgreSQL timeout".into(),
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
    };
    PostgresConnector::new()
        .connect(&config, Some("oxbow"))
        .await
        .expect("the integration database is reachable")
}

async fn first_value(session: &dyn Session, sql: &str) -> Cell {
    let sink = RecordingSink::default();
    session.execute(sql, &[], &sink).await.expect("it runs");
    sink.events()
        .into_iter()
        .find_map(|event| match event {
            SinkEvent::Rows(rows) => Some(rows[0][0].clone()),
            SinkEvent::Columns(_) => None,
        })
        .expect("one row")
}

#[tokio::test]
#[ignore = "needs the compose PostgreSQL (docker compose up -d --wait)"]
async fn a_statement_past_the_timeout_is_stopped_and_reported_as_timed_out() {
    let session = connect().await;
    let started = Instant::now();

    let result = session
        .execute_with_timeout(
            "SELECT pg_sleep(30)",
            &[],
            &RecordingSink::default(),
            ONE_SECOND,
        )
        .await;

    assert_eq!(result.err(), Some(DriverError::TimedOut { seconds: 1 }));
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[tokio::test]
#[ignore = "needs the compose PostgreSQL (docker compose up -d --wait)"]
async fn the_limit_is_gone_after_the_statement() {
    let session = connect().await;
    session
        .execute_with_timeout("SELECT 1", &[], &RecordingSink::default(), ONE_SECOND)
        .await
        .unwrap();
    let _ = session
        .execute_with_timeout(
            "SELECT pg_sleep(30)",
            &[],
            &RecordingSink::default(),
            ONE_SECOND,
        )
        .await;

    let setting = first_value(
        session.as_ref(),
        "SELECT current_setting('statement_timeout')",
    )
    .await;

    assert_eq!(setting, Cell::Text("0".into()));
    // Without a timeout a statement longer than the earlier limit runs to its end.
    session
        .execute("SELECT pg_sleep(1.5)", &[], &RecordingSink::default())
        .await
        .expect("no limit applies");
}

#[tokio::test]
#[ignore = "needs the compose PostgreSQL (docker compose up -d --wait)"]
async fn a_cancel_under_a_timeout_stays_a_cancel() {
    let session = connect().await;
    let sink = RecordingSink::default();

    let (result, cancelled) = tokio::join!(
        session.execute_with_timeout(
            "SELECT pg_sleep(30)",
            &[],
            &sink,
            Some(Duration::from_secs(20))
        ),
        async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            session.cancel().await
        }
    );

    cancelled.unwrap();
    assert_eq!(result.err(), Some(DriverError::Cancelled));
}

#[tokio::test]
#[ignore = "needs the compose PostgreSQL (docker compose up -d --wait)"]
async fn a_statement_inside_the_timeout_runs_normally() {
    let session = connect().await;

    let summary = session
        .execute_with_timeout(
            "SELECT pg_sleep(0.2)",
            &[],
            &RecordingSink::default(),
            ONE_SECOND,
        )
        .await
        .unwrap();

    assert_eq!(summary.rows_returned, 1);
}

#[tokio::test]
#[ignore = "needs the compose PostgreSQL (docker compose up -d --wait)"]
async fn a_timeout_inside_a_transaction_leaves_it_to_roll_back() {
    let session = connect().await;
    let sink = RecordingSink::default();
    session.execute("BEGIN", &[], &sink).await.unwrap();
    let timed_out = session
        .execute_with_timeout("SELECT pg_sleep(30)", &[], &sink, ONE_SECOND)
        .await;
    assert_eq!(timed_out.err(), Some(DriverError::TimedOut { seconds: 1 }));

    // The transaction block is aborted: only ROLLBACK works, and it works under a timeout too.
    session
        .execute_with_timeout("ROLLBACK", &[], &sink, ONE_SECOND)
        .await
        .unwrap();

    assert_eq!(
        first_value(session.as_ref(), "SELECT 1").await,
        Cell::Int(1)
    );
}
