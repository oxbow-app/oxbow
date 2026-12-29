//! Row counts for table tabs against a real PostgreSQL on `localhost:54329` (user, password and
//! database `oxbow`). Each test uses its own tables. Run with the server up:
//!
//! `cargo test --all-features --test postgres_row_count -- --ignored`

#![cfg(feature = "contract-tests")]

use std::time::Duration;

use oxbow_lib::domain::{Cell, ConnectionConfig, DriverError, EngineKind, TableView, TlsMode};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::edits::key_filter;
use oxbow_lib::sessions::{TableTarget, count_rows};

const PASSWORD: &str = "oxbow";
const ENGINE: EngineKind = EngineKind::Postgres;

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-row-count".into(),
        name: "Integration row count".into(),
        engine: ENGINE,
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

async fn run(session: &dyn Session, sql: &str) {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
}

/// A fresh table `name` with `rows` rows numbered from 1 in `n`.
async fn numbers(session: &dyn Session, name: &str, rows: u32) {
    run(session, &format!("DROP TABLE IF EXISTS {name} CASCADE")).await;
    run(
        session,
        &format!("CREATE TABLE {name} (n int PRIMARY KEY, label text)"),
    )
    .await;
    run(
        session,
        &format!("INSERT INTO {name} SELECT n, 'row ' || n FROM generate_series(1, {rows}) AS n"),
    )
    .await;
}

fn filtered(filter: &str) -> TableView {
    TableView {
        sort: Vec::new(),
        filter: Some(filter.into()),
    }
}

async fn count(session: &dyn Session, table: &str, view: &TableView) -> Result<u64, DriverError> {
    count_rows(
        session,
        ENGINE,
        TableTarget {
            schema: "public",
            table,
            view,
        },
        None,
    )
    .await
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_count_without_a_filter_counts_every_row() {
    let session = connect().await;
    numbers(&*session, "rowcount_it_all", 1234).await;

    let rows = count(&*session, "rowcount_it_all", &TableView::default()).await;

    assert_eq!(rows, Ok(1234));
    run(&*session, "DROP TABLE rowcount_it_all").await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_count_with_a_filter_counts_the_rows_the_pages_show() {
    let session = connect().await;
    numbers(&*session, "rowcount_it_filtered", 1000).await;

    let rows = count(
        &*session,
        "rowcount_it_filtered",
        &filtered("n > 900 -- the last hundred"),
    )
    .await;

    assert_eq!(rows, Ok(100));
    run(&*session, "DROP TABLE rowcount_it_filtered").await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_count_past_the_timeout_is_stopped() {
    let session = connect().await;
    numbers(&*session, "rowcount_it_slow", 1).await;
    let view = filtered("pg_sleep(3) IS NOT NULL");

    let result = count_rows(
        &*session,
        ENGINE,
        TableTarget {
            schema: "public",
            table: "rowcount_it_slow",
            view: &view,
        },
        Some(Duration::from_secs(1)),
    )
    .await;

    assert!(
        matches!(result, Err(DriverError::TimedOut { .. })),
        "{result:?}"
    );
    run(&*session, "DROP TABLE rowcount_it_slow").await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_row_key_filter_selects_exactly_that_row() {
    let session = connect().await;
    numbers(&*session, "rowcount_it_key", 20).await;
    run(
        &*session,
        r"UPDATE rowcount_it_key SET label = 'it''s a \ path' WHERE n = 7",
    )
    .await;
    let key = vec![
        ("n".to_owned(), Cell::Int(7)),
        ("label".to_owned(), Cell::Text(r"it's a \ path".into())),
    ];
    let filter = key_filter(ENGINE, &[key.as_slice()]).unwrap();

    let rows = count(&*session, "rowcount_it_key", &filtered(&filter)).await;

    assert_eq!(rows, Ok(1), "{filter}");
    run(&*session, "DROP TABLE rowcount_it_key").await;
}
