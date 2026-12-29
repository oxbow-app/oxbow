//! Search Data against a real PostgreSQL on `localhost:54329` (user, password and database `oxbow`). Each
//! test uses its own schema. Run with the server up:
//!
//! `cargo test --all-features --test postgres_data_search -- --ignored`

#![cfg(feature = "contract-tests")]

use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use oxbow_lib::data_search::{
    MatchMode, SearchEvent, SearchOptions, SearchRequest, SearchTable, SkipReason, search_tables,
};
use oxbow_lib::domain::{ConnectionConfig, EngineKind, TableView, TlsMode};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::sessions::{TableTarget, count_rows};

const ENGINE: EngineKind = EngineKind::Postgres;

async fn connect() -> Box<dyn Session> {
    let config = ConnectionConfig {
        id: "it-data-search".into(),
        name: "Integration data search".into(),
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
    };
    PostgresConnector::new()
        .connect(&config, Some("oxbow"))
        .await
        .expect("the integration database is reachable")
}

async fn run(session: &dyn Session, sql: &str) {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
}

/// A fresh `schema` with `people` (text, a number and a UUID) and `orders` (numbers only).
async fn fixture(session: &dyn Session, schema: &str) {
    for sql in [
        format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
        format!("CREATE SCHEMA {schema}"),
        format!(
            "CREATE TABLE {schema}.people (id uuid PRIMARY KEY, name varchar(40), \
             note text, age int4)"
        ),
        format!(
            "INSERT INTO {schema}.people VALUES \
             ('6f1c2a4e-0b7d-4c55-9a51-2f1e8d3c7b90', 'Ann Lee', '50% off', 42), \
             ('0d3c5b1a-7e2f-4a9b-8c6d-1e2f3a4b5c6d', 'JOANNA', NULL, 7), \
             ('a1b2c3d4-e5f6-4a7b-8c9d-0e1f2a3b4c5d', 'Bob', 'c:\\ann', 420)"
        ),
        format!("CREATE TABLE {schema}.orders (id int8 PRIMARY KEY, total numeric(10,2))"),
        format!("INSERT INTO {schema}.orders VALUES (1, 42.00), (2, 9.50)"),
        format!(
            "CREATE VIEW {schema}.slow AS SELECT g::text AS label \
             FROM generate_series(1, 1000000000) g"
        ),
    ] {
        run(session, &sql).await;
    }
}

fn request(schema: &str, value: &str, mode: MatchMode, numbers: bool) -> SearchRequest {
    request_in(
        schema,
        &["people", "orders", "missing"],
        value,
        mode,
        numbers,
    )
}

fn request_in(
    schema: &str,
    tables: &[&str],
    value: &str,
    mode: MatchMode,
    numbers: bool,
) -> SearchRequest {
    SearchRequest {
        options: SearchOptions {
            value: value.into(),
            mode,
            numbers,
            uuids: true,
        },
        tables: tables
            .iter()
            .map(|table| SearchTable {
                schema: schema.into(),
                table: (*table).into(),
            })
            .collect(),
        table_timeout_seconds: 1,
    }
}

/// The matched tables with their counts and filters, and how many tables were skipped.
async fn search(
    session: &dyn Session,
    request: &SearchRequest,
) -> (Vec<(String, u64, String)>, usize) {
    let events = Mutex::new(Vec::new());
    let progress = |event| events.lock().unwrap().push(event);
    search_tables(session, ENGINE, request, &AtomicBool::new(false), &progress)
        .await
        .unwrap();
    let events = events.into_inner().unwrap();
    let matched = events
        .iter()
        .filter_map(|event| match event {
            SearchEvent::Matched {
                table,
                rows,
                filter,
                ..
            } => Some((table.table.clone(), *rows, filter.clone())),
            _ => None,
        })
        .collect();
    let skipped = events
        .iter()
        .filter(|event| matches!(event, SearchEvent::Skipped { .. }))
        .count();
    (matched, skipped)
}

async fn tab_count(session: &dyn Session, schema: &str, table: &str, filter: &str) -> u64 {
    let view = TableView {
        sort: Vec::new(),
        filter: Some(filter.into()),
    };
    count_rows(
        session,
        ENGINE,
        TableTarget {
            schema,
            table,
            view: &view,
        },
        None,
    )
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "needs the compose PostgreSQL"]
async fn contains_ignores_case_and_the_filter_shows_the_rows_counted() {
    let session = connect().await;
    fixture(&*session, "search_contains").await;

    let (matched, skipped) = search(
        &*session,
        &request("search_contains", "ann", MatchMode::Contains, false),
    )
    .await;

    assert_eq!(skipped, 1, "the missing table is skipped");
    let [(table, rows, filter)] = matched.as_slice() else {
        panic!("only people matches: {matched:?}");
    };
    assert_eq!((table.as_str(), *rows), ("people", 3));
    assert_eq!(
        tab_count(&*session, "search_contains", "people", filter).await,
        3
    );
}

#[tokio::test]
#[ignore = "needs the compose PostgreSQL"]
async fn wildcards_in_the_value_match_themselves() {
    let session = connect().await;
    fixture(&*session, "search_wildcards").await;

    let (matched, _) = search(
        &*session,
        &request("search_wildcards", "0% o", MatchMode::Contains, false),
    )
    .await;

    assert_eq!(matched.len(), 1);
    assert_eq!(matched[0].1, 1);
}

#[tokio::test]
#[ignore = "needs the compose PostgreSQL"]
async fn exact_numbers_find_integers_and_decimals() {
    let session = connect().await;
    fixture(&*session, "search_numbers").await;

    let (matched, _) = search(
        &*session,
        &request("search_numbers", "42", MatchMode::Exact, true),
    )
    .await;

    let counts: Vec<(&str, u64)> = matched
        .iter()
        .map(|(table, rows, _)| (table.as_str(), *rows))
        .collect();
    assert_eq!(counts, [("people", 1), ("orders", 1)]);
    for (table, _, filter) in &matched {
        assert_eq!(
            tab_count(&*session, "search_numbers", table, filter).await,
            1
        );
    }
}

#[tokio::test]
#[ignore = "needs the compose PostgreSQL"]
async fn an_exact_uuid_finds_its_row() {
    let session = connect().await;
    fixture(&*session, "search_uuid").await;

    let (matched, _) = search(
        &*session,
        &request(
            "search_uuid",
            "0d3c5b1a-7e2f-4a9b-8c6d-1e2f3a4b5c6d",
            MatchMode::Exact,
            false,
        ),
    )
    .await;

    assert_eq!(matched.len(), 1);
    assert_eq!(matched[0].1, 1);
}

#[tokio::test]
#[ignore = "needs the compose PostgreSQL"]
async fn a_table_past_its_time_limit_is_skipped_and_the_next_one_searched() {
    let session = connect().await;
    fixture(&*session, "search_timeout").await;
    let request = request_in(
        "search_timeout",
        &["slow", "people"],
        "ann",
        MatchMode::Contains,
        false,
    );
    let events = Mutex::new(Vec::new());
    let progress = |event| events.lock().unwrap().push(event);

    let summary = search_tables(
        &*session,
        ENGINE,
        &request,
        &AtomicBool::new(false),
        &progress,
    )
    .await
    .unwrap();

    let events = events.into_inner().unwrap();
    assert!(events.iter().any(|event| matches!(
        event,
        SearchEvent::Skipped {
            reason: SkipReason::TimedOut { .. },
            ..
        }
    )));
    assert_eq!(summary.matched, 1);
}
