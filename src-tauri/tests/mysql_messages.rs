//! Server messages against the compose MySQL: warnings a statement reports arrive in its summary. Run with:
//!
//! `cargo test --all-features --test mysql_messages -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

use oxbow_lib::domain::{ConnectionConfig, QuerySummary, TlsMode};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::{Connector, Session};

async fn connect() -> Box<dyn Session> {
    let config = ConnectionConfig {
        id: "it-mysql-messages".into(),
        name: "Integration MySQL messages".into(),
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
    };
    mysql_target::connector()
        .connect(&config, Some("oxbow"))
        .await
        .expect("the integration database is reachable")
}

async fn run(session: &dyn Session, sql: &str) -> QuerySummary {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .expect("the statement runs")
}

#[tokio::test]
#[ignore = "needs the compose MySQL (docker compose up -d --wait)"]
async fn a_note_from_drop_if_exists_arrives() {
    let session = connect().await;

    let summary = run(session.as_ref(), "DROP TABLE IF EXISTS nope").await;

    assert_eq!(summary.messages.len(), 1);
    assert_eq!(summary.messages[0].severity, "Note");
    assert_eq!(summary.messages[0].code.as_deref(), Some("1051"));
}

#[tokio::test]
#[ignore = "needs the compose MySQL (docker compose up -d --wait)"]
async fn a_truncation_warning_arrives_and_the_next_statement_is_clean() {
    let session = connect().await;
    run(session.as_ref(), "SET SESSION sql_mode = ''").await;
    run(session.as_ref(), "DROP TEMPORARY TABLE IF EXISTS msg_t").await;
    run(
        session.as_ref(),
        "CREATE TEMPORARY TABLE msg_t (v VARCHAR(2))",
    )
    .await;

    let truncated = run(session.as_ref(), "INSERT INTO msg_t VALUES ('abcdef')").await;
    let after = run(session.as_ref(), "SELECT 1").await;

    assert_eq!(truncated.messages.len(), 1);
    assert_eq!(truncated.messages[0].severity, "Warning");
    assert_eq!(truncated.messages[0].code.as_deref(), Some("1265"));
    assert!(after.messages.is_empty());
}

#[tokio::test]
#[ignore = "needs the compose MySQL (docker compose up -d --wait)"]
async fn a_cast_warning_arrives_with_a_result_set() {
    let session = connect().await;

    let summary = run(session.as_ref(), "SELECT CAST('abc' AS SIGNED)").await;

    assert_eq!(summary.rows_returned, 1);
    assert_eq!(summary.messages.len(), 1);
    assert_eq!(summary.messages[0].code.as_deref(), Some("1292"));
}

const TIMEOUT: Option<std::time::Duration> = Some(std::time::Duration::from_secs(30));

async fn run_with_timeout(session: &dyn Session, sql: &str) -> (QuerySummary, usize) {
    let sink = RecordingSink::default();
    let summary = session
        .execute_with_timeout(sql, &[], &sink, TIMEOUT)
        .await
        .expect("the statement runs");
    let rows = sink
        .events()
        .iter()
        .map(|event| match event {
            SinkEvent::Rows(rows) => rows.len(),
            SinkEvent::Columns(_) => 0,
        })
        .sum();
    (summary, rows)
}

#[tokio::test]
#[ignore = "needs the compose MySQL (docker compose up -d --wait)"]
async fn a_cast_warning_arrives_with_a_query_timeout_armed() {
    let session = connect().await;

    let (summary, _) = run_with_timeout(session.as_ref(), "SELECT CAST('abc' AS SIGNED)").await;

    assert_eq!(summary.messages.len(), 1, "{:?}", summary.messages);
}

#[tokio::test]
#[ignore = "needs the compose MySQL (docker compose up -d --wait)"]
async fn show_warnings_reads_the_previous_statement_with_a_query_timeout_armed() {
    let session = connect().await;
    run_with_timeout(session.as_ref(), "SELECT CAST('abc' AS SIGNED)").await;

    let (_, rows) = run_with_timeout(session.as_ref(), "SHOW WARNINGS").await;

    assert_eq!(rows, 1);
}
