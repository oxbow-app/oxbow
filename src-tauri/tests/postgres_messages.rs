//! Server messages against the compose PostgreSQL: notices and warnings raised by a statement arrive in its
//! summary. Run with:
//!
//! `cargo test --all-features --test postgres_messages -- --ignored`

#![cfg(feature = "contract-tests")]

use oxbow_lib::domain::{ConnectionConfig, EngineKind, QuerySummary, TlsMode};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};

async fn connect() -> Box<dyn Session> {
    let config = ConnectionConfig {
        id: "it-postgres-messages".into(),
        name: "Integration PostgreSQL messages".into(),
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

async fn run(session: &dyn Session, sql: &str) -> QuerySummary {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .expect("the statement runs")
}

#[tokio::test]
#[ignore = "needs the compose PostgreSQL (docker compose up -d --wait)"]
async fn raise_notice_and_warning_arrive_in_order() {
    let session = connect().await;

    let summary = run(
        session.as_ref(),
        "DO $$ BEGIN RAISE NOTICE 'hi %', 1; RAISE WARNING 'w'; END $$",
    )
    .await;

    let seen: Vec<(&str, &str)> = summary
        .messages
        .iter()
        .map(|m| (m.severity.as_str(), m.message.as_str()))
        .collect();
    assert_eq!(seen, [("NOTICE", "hi 1"), ("WARNING", "w")]);
    assert_eq!(summary.messages[0].code.as_deref(), Some("00000"));
}

#[tokio::test]
#[ignore = "needs the compose PostgreSQL (docker compose up -d --wait)"]
async fn a_server_notice_arrives_and_the_next_statement_starts_clean() {
    let session = connect().await;

    let dropped = run(session.as_ref(), "DROP TABLE IF EXISTS nope").await;
    let after = run(session.as_ref(), "SELECT 1").await;

    assert_eq!(dropped.messages.len(), 1);
    assert_eq!(dropped.messages[0].severity, "NOTICE");
    assert!(
        dropped.messages[0]
            .message
            .contains("does not exist, skipping")
    );
    assert!(after.messages.is_empty());
}

#[tokio::test]
#[ignore = "needs the compose PostgreSQL (docker compose up -d --wait)"]
async fn messages_are_capped_per_statement() {
    let session = connect().await;

    let summary = run(
        session.as_ref(),
        "DO $$ BEGIN FOR i IN 1..250 LOOP RAISE NOTICE 'n %', i; END LOOP; END $$",
    )
    .await;

    assert_eq!(summary.messages.len(), 100);
    assert_eq!(summary.messages[0].message, "n 1");
}
