//! The driver contract against a real PostgreSQL on `localhost:54329` (user, password and database
//! `oxbow`). Every test is `#[ignore]`d so a plain `cargo test` reports them as ignored; with the server
//! running, run them with:
//!
//! `cargo test --all-features --test postgres_contract -- --ignored`

#![cfg(feature = "contract-tests")]

use oxbow_lib::domain::{Cell, ConnectionConfig, DriverError, EngineKind, TlsMode};
use oxbow_lib::drivers::contract::{self, RecordingSink, SinkEvent};
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};

const PASSWORD: &str = "oxbow";

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-postgres".into(),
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

async fn connect() -> Box<dyn Session> {
    PostgresConnector::new()
        .connect(&config(), Some(PASSWORD))
        .await
        .expect("the integration database is reachable")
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
async fn postgres_satisfies_the_driver_contract() {
    let session = connect().await;

    // More rows than one batch, so batching is exercised too.
    contract::assert_session_contract(
        session.as_ref(),
        "select n from generate_series(1, 1234) as n",
        1234,
        // Far more rows than the test reads before cancelling.
        "select n from generate_series(1, 100000000) as n",
    )
    .await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_wrong_password_is_an_authentication_failure() {
    let result = PostgresConnector::new()
        .connect(&config(), Some("not-the-password"))
        .await;

    assert!(matches!(
        result.err(),
        Some(DriverError::AuthenticationFailed { .. })
    ));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_database_that_does_not_exist_is_not_found() {
    let mut config = config();
    config.database = Some("no_such_database".into());

    let result = PostgresConnector::new()
        .connect(&config, Some(PASSWORD))
        .await;

    assert!(
        matches!(&result, Err(DriverError::DatabaseNotFound { .. })),
        "unexpected result: {:?}",
        result.err()
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn common_types_map_to_their_cells() {
    let session = connect().await;
    let sink = RecordingSink::default();

    session
        .execute(
            "select true, 7::int2, 1.5::float8, 12345678901234567890.123::numeric, 'x'::text, \
             '\\x00ff'::bytea, '{\"a\":1}'::jsonb, '123e4567-e89b-12d3-a456-426614174000'::uuid, \
             '2026-10-21'::date, '01:56:09.5'::time, '2026-10-21 01:56:09'::timestamp, \
             '2026-10-21 04:56:09+00'::timestamptz, array[1, null, 3]::int4[], null::int4",
            &[],
            &sink,
        )
        .await
        .expect("the type query runs");

    assert_eq!(
        rows(&sink),
        [vec![
            Cell::Bool(true),
            Cell::Int(7),
            Cell::Float(1.5),
            Cell::Decimal("12345678901234567890.123".into()),
            Cell::Text("x".into()),
            Cell::Bytes(vec![0x00, 0xff]),
            // jsonb is stored parsed; the server prints it back in its own normalized form.
            Cell::Json(r#"{"a": 1}"#.into()),
            Cell::Uuid("123e4567-e89b-12d3-a456-426614174000".into()),
            Cell::Date("2026-10-21".into()),
            Cell::Time("01:56:09.5".into()),
            Cell::Timestamp("2026-10-21T01:56:09".into()),
            Cell::TimestampTz("2026-10-21T04:56:09+00:00".into()),
            Cell::Array(vec![Cell::Int(1), Cell::Null, Cell::Int(3)]),
            Cell::Null,
        ]]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn statements_without_rows_report_affected_rows() {
    let session = connect().await;
    let sink = RecordingSink::default();
    session
        .execute(
            "create temporary table it_affected as select generate_series(1, 3) as n",
            &[],
            &sink,
        )
        .await
        .expect("the temporary table is created");

    let summary = session
        .execute("update it_affected set n = n + 1", &[], &sink)
        .await
        .expect("the update runs");

    assert_eq!(summary.rows_affected, Some(3));
    assert_eq!(summary.rows_returned, 0);
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn cancel_stops_a_running_statement() {
    let session = connect().await;
    let sink = RecordingSink::default();

    let (result, cancelled) =
        tokio::join!(session.execute("select pg_sleep(30)", &[], &sink), async {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            session.cancel().await
        });

    cancelled.expect("the cancel request is sent");
    assert_eq!(result.err(), Some(DriverError::Cancelled));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn schema_lists_public_and_hides_system_schemas() {
    let session = connect().await;

    let tree = session.schema().await.expect("the schema loads");

    let names: Vec<&str> = tree
        .schemas
        .iter()
        .map(|schema| schema.name.as_str())
        .collect();
    assert!(names.contains(&"public"));
    assert!(!names.contains(&"pg_catalog"));
    assert!(!names.contains(&"information_schema"));
}
