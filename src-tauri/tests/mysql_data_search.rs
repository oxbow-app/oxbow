//! Search Data against the compose MySQL (or MariaDB with `OXBOW_MYSQL_TARGET=mariadb`), user, password and
//! database `oxbow`. Each test uses its own tables, named after the test. Run with the server up:
//!
//! `cargo test --all-features --test mysql_data_search -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use oxbow_lib::data_search::{
    MatchMode, SearchEvent, SearchOptions, SearchRequest, SearchTable, SkipReason, search_tables,
};
use oxbow_lib::domain::{ConnectionConfig, TableView, TlsMode};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::sessions::{TableTarget, count_rows};

const SCHEMA: &str = "oxbow";

async fn connect() -> Box<dyn Session> {
    let config = ConnectionConfig {
        id: "it-mysql-data-search".into(),
        name: "Integration MySQL data search".into(),
        engine: mysql_target::engine(),
        host: "localhost".into(),
        port: mysql_target::port(),
        user: "oxbow".into(),
        database: Some(SCHEMA.into()),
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

async fn run(session: &dyn Session, sql: &str) {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
}

/// Fresh `<prefix>_people` (text with a binary collation, a number and a UUID as text), `<prefix>_orders`
/// (numbers only) and `<prefix>_slow`, a view of a billion rows.
async fn fixture(session: &dyn Session, prefix: &str) {
    for sql in [
        format!("DROP VIEW IF EXISTS {prefix}_slow"),
        format!("DROP TABLE IF EXISTS {prefix}_people, {prefix}_orders, {prefix}_digits"),
        format!(
            "CREATE TABLE {prefix}_people (id char(36) PRIMARY KEY, \
             name varchar(40) COLLATE utf8mb4_bin, note text, age int)"
        ),
        format!(
            "INSERT INTO {prefix}_people VALUES \
             ('6f1c2a4e-0b7d-4c55-9a51-2f1e8d3c7b90', 'Ann Lee', '50% off', 42), \
             ('0d3c5b1a-7e2f-4a9b-8c6d-1e2f3a4b5c6d', 'JOANNA', NULL, 7), \
             ('a1b2c3d4-e5f6-4a7b-8c9d-0e1f2a3b4c5d', 'Bob', 'c:\\\\ann', 420)"
        ),
        format!("CREATE TABLE {prefix}_orders (id bigint PRIMARY KEY, total decimal(10,2))"),
        format!("INSERT INTO {prefix}_orders VALUES (1, 42.00), (2, 9.50)"),
        format!("CREATE TABLE {prefix}_digits (n int)"),
        format!("INSERT INTO {prefix}_digits VALUES (0),(1),(2),(3),(4),(5),(6),(7),(8),(9)"),
        format!(
            "CREATE VIEW {prefix}_slow AS SELECT CONCAT(a.n, b.n, c.n, d.n, e.n, f.n, g.n, h.n, i.n) AS label \
             FROM {prefix}_digits a, {prefix}_digits b, {prefix}_digits c, {prefix}_digits d, \
             {prefix}_digits e, {prefix}_digits f, {prefix}_digits g, {prefix}_digits h, {prefix}_digits i"
        ),
    ] {
        run(session, &sql).await;
    }
}

fn request(
    prefix: &str,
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
                schema: SCHEMA.into(),
                table: format!("{prefix}_{table}"),
            })
            .collect(),
        table_timeout_seconds: 1,
    }
}

/// The events of searching `request`, and how it ended.
async fn search(session: &dyn Session, request: &SearchRequest) -> (Vec<SearchEvent>, usize) {
    let events = Mutex::new(Vec::new());
    let progress = |event| events.lock().unwrap().push(event);
    let summary = search_tables(
        session,
        mysql_target::engine(),
        request,
        &AtomicBool::new(false),
        &progress,
    )
    .await
    .unwrap();
    (events.into_inner().unwrap(), summary.matched)
}

/// The matched tables with their counts and filters.
fn matches(events: &[SearchEvent]) -> Vec<(String, u64, String)> {
    events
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
        .collect()
}

async fn tab_count(session: &dyn Session, table: &str, filter: &str) -> u64 {
    let view = TableView {
        sort: Vec::new(),
        filter: Some(filter.into()),
    };
    count_rows(
        session,
        mysql_target::engine(),
        TableTarget {
            schema: SCHEMA,
            table,
            view: &view,
        },
        None,
    )
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "needs the compose MySQL"]
async fn contains_ignores_case_even_in_a_binary_collation() {
    let session = connect().await;
    fixture(&*session, "ds_contains").await;

    let (events, _) = search(
        &*session,
        &request(
            "ds_contains",
            &["people", "orders", "missing"],
            "ann",
            MatchMode::Contains,
            false,
        ),
    )
    .await;

    let matched = matches(&events);
    let [(table, rows, filter)] = matched.as_slice() else {
        panic!("only people matches: {matched:?}");
    };
    assert_eq!((table.as_str(), *rows), ("ds_contains_people", 3));
    assert_eq!(tab_count(&*session, table, filter).await, 3);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, SearchEvent::Skipped { .. }))
    );
}

#[tokio::test]
#[ignore = "needs the compose MySQL"]
async fn wildcards_and_backslashes_in_the_value_match_themselves() {
    let session = connect().await;
    fixture(&*session, "ds_wildcards").await;

    for value in ["0% o", "c:\\a"] {
        let (events, _) = search(
            &*session,
            &request(
                "ds_wildcards",
                &["people"],
                value,
                MatchMode::Contains,
                false,
            ),
        )
        .await;

        let matched = matches(&events);
        assert_eq!(matched.len(), 1, "{value}");
        assert_eq!(matched[0].1, 1, "{value}");
    }
}

#[tokio::test]
#[ignore = "needs the compose MySQL"]
async fn exact_numbers_find_integers_and_decimals() {
    let session = connect().await;
    fixture(&*session, "ds_numbers").await;

    let (events, _) = search(
        &*session,
        &request(
            "ds_numbers",
            &["people", "orders"],
            "42",
            MatchMode::Exact,
            true,
        ),
    )
    .await;

    let matched = matches(&events);
    assert_eq!(matched.len(), 2);
    for (table, rows, filter) in &matched {
        assert_eq!(*rows, 1);
        assert_eq!(tab_count(&*session, table, filter).await, 1);
    }
}

#[tokio::test]
#[ignore = "needs the compose MySQL"]
async fn a_table_past_its_time_limit_is_skipped_and_the_next_one_searched() {
    let session = connect().await;
    fixture(&*session, "ds_timeout").await;

    let (events, matched) = search(
        &*session,
        &request(
            "ds_timeout",
            &["slow", "people"],
            "ann",
            MatchMode::Contains,
            false,
        ),
    )
    .await;

    assert!(events.iter().any(|event| matches!(
        event,
        SearchEvent::Skipped {
            reason: SkipReason::TimedOut { .. },
            ..
        }
    )));
    assert_eq!(matched, 1);
}
