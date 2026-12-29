//! Row counts for table tabs against a real MySQL on `localhost:33069` (user, password and
//! database `oxbow`). Each test uses its own tables. Run with the server up:
//!
//! `cargo test --all-features --test mysql_row_count -- --ignored`

#![cfg(feature = "contract-tests")]

use std::time::Duration;

use oxbow_lib::domain::{Cell, ConnectionConfig, DriverError, EngineKind, TableView, TlsMode};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::mysql::MySqlConnector;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::edits::key_filter;
use oxbow_lib::sessions::{TableTarget, count_rows};

const PASSWORD: &str = "oxbow";
const ENGINE: EngineKind = EngineKind::MySql;
const SCHEMA: &str = "oxbow";

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-row-count".into(),
        name: "Integration row count".into(),
        engine: ENGINE,
        host: "localhost".into(),
        port: 33069,
        user: "oxbow".into(),
        database: Some(SCHEMA.into()),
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
    MySqlConnector::new()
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

/// A fresh table `name` with `rows` rows (at most 1,000, the default recursion depth) numbered from 1 in `n`.
async fn numbers(session: &dyn Session, name: &str, rows: u32) {
    run(session, &format!("DROP TABLE IF EXISTS {name}")).await;
    run(
        session,
        &format!("CREATE TABLE {name} (n int PRIMARY KEY, label varchar(20))"),
    )
    .await;
    run(
        session,
        &format!(
            "INSERT INTO {name} WITH RECURSIVE seq (n) AS \
             (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < {rows}) \
             SELECT n, CONCAT('row ', n) FROM seq"
        ),
    )
    .await;
}

fn filtered(filter: &str) -> TableView {
    TableView {
        sort: Vec::new(),
        filter: Some(filter.into()),
    }
}

async fn count(
    session: &dyn Session,
    table: &str,
    view: &TableView,
    timeout: Option<Duration>,
) -> Result<u64, DriverError> {
    count_rows(
        session,
        ENGINE,
        TableTarget {
            schema: SCHEMA,
            table,
            view,
        },
        timeout,
    )
    .await
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_count_without_a_filter_counts_every_row() {
    let session = connect().await;
    numbers(&*session, "rowcount_it_all", 789).await;

    let rows = count(&*session, "rowcount_it_all", &TableView::default(), None).await;

    assert_eq!(rows, Ok(789));
    run(&*session, "DROP TABLE rowcount_it_all").await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_count_with_a_filter_counts_the_rows_the_pages_show() {
    let session = connect().await;
    numbers(&*session, "rowcount_it_filtered", 1000).await;

    let rows = count(
        &*session,
        "rowcount_it_filtered",
        &filtered("n > 900 # the last hundred"),
        None,
    )
    .await;

    assert_eq!(rows, Ok(100));
    run(&*session, "DROP TABLE rowcount_it_filtered").await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_count_past_the_timeout_is_stopped() {
    let session = connect().await;
    numbers(&*session, "rowcount_it_slow", 1).await;

    let result = count(
        &*session,
        "rowcount_it_slow",
        &filtered("SLEEP(3) = 0"),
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
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_row_key_filter_selects_exactly_that_row() {
    let session = connect().await;
    numbers(&*session, "rowcount_it_key", 20).await;
    run(
        &*session,
        r"UPDATE rowcount_it_key SET label = 'it''s a \\ path' WHERE n = 7",
    )
    .await;
    let key = vec![
        ("n".to_owned(), Cell::Int(7)),
        ("label".to_owned(), Cell::Text(r"it's a \ path".into())),
    ];
    let filter = key_filter(ENGINE, &[key.as_slice()]).unwrap();

    let rows = count(&*session, "rowcount_it_key", &filtered(&filter), None).await;

    assert_eq!(rows, Ok(1), "{filter}");
    run(&*session, "DROP TABLE rowcount_it_key").await;
}
