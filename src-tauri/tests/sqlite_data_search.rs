//! Search Data over a real SQLite file. No server needed.

#![cfg(feature = "contract-tests")]

use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use oxbow_lib::data_search::{
    MatchMode, SearchEvent, SearchOptions, SearchRequest, SearchTable, search_tables,
};
use oxbow_lib::domain::{ConnectionConfig, EngineKind, TableView, TlsMode};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::sqlite::SqliteConnector;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::sessions::{TableTarget, count_rows};
use tempfile::NamedTempFile;

const ENGINE: EngineKind = EngineKind::Sqlite;

/// A fresh file with `people` (text, an untyped column and a number) and `orders` (numbers only).
async fn connect() -> (NamedTempFile, Box<dyn Session>) {
    let file = NamedTempFile::new().unwrap();
    let config = ConnectionConfig {
        id: "it-sqlite-data-search".into(),
        name: "Integration SQLite data search".into(),
        engine: ENGINE,
        host: String::new(),
        port: 0,
        user: String::new(),
        database: Some(file.path().to_string_lossy().into_owned()),
        tls: TlsMode::Disable,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    };
    let session = SqliteConnector::new().connect(&config, None).await.unwrap();
    for sql in [
        "CREATE TABLE people (id integer PRIMARY KEY, name text, extra, age integer)",
        "INSERT INTO people VALUES (1, 'Ann Lee', '50% off', 42), (2, 'JOANNA', NULL, 7), \
         (3, 'Bob', 'banner', 420)",
        "CREATE TABLE orders (id integer PRIMARY KEY, total real)",
        "INSERT INTO orders VALUES (1, 42.0), (2, 9.5)",
    ] {
        session
            .execute(sql, &[], &RecordingSink::default())
            .await
            .unwrap_or_else(|error| panic!("{sql} failed: {error}"));
    }
    (file, session)
}

fn request(value: &str, mode: MatchMode, numbers: bool) -> SearchRequest {
    SearchRequest {
        options: SearchOptions {
            value: value.into(),
            mode,
            numbers,
            uuids: false,
        },
        tables: ["people", "orders"]
            .iter()
            .map(|table| SearchTable {
                schema: "main".into(),
                table: (*table).into(),
            })
            .collect(),
        table_timeout_seconds: 10,
    }
}

/// The matched tables with their counts and filters.
async fn search(session: &dyn Session, request: &SearchRequest) -> Vec<(String, u64, String)> {
    let events = Mutex::new(Vec::new());
    let progress = |event| events.lock().unwrap().push(event);
    search_tables(session, ENGINE, request, &AtomicBool::new(false), &progress)
        .await
        .unwrap();
    events
        .into_inner()
        .unwrap()
        .into_iter()
        .filter_map(|event| match event {
            SearchEvent::Matched {
                table,
                rows,
                filter,
                ..
            } => Some((table.table, rows, filter)),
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
        ENGINE,
        TableTarget {
            schema: "main",
            table,
            view: &view,
        },
        None,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn contains_ignores_case_and_searches_untyped_columns() {
    let (_file, session) = connect().await;

    let matched = search(&*session, &request("ann", MatchMode::Contains, false)).await;

    let [(table, rows, filter)] = matched.as_slice() else {
        panic!("only people matches: {matched:?}");
    };
    assert_eq!((table.as_str(), *rows), ("people", 3));
    assert_eq!(tab_count(&*session, table, filter).await, 3);
}

#[tokio::test]
async fn exact_numbers_find_integers_and_reals() {
    let (_file, session) = connect().await;

    let matched = search(&*session, &request("42", MatchMode::Exact, true)).await;

    assert_eq!(matched.len(), 2);
    for (table, rows, filter) in &matched {
        assert_eq!(*rows, 1);
        assert_eq!(tab_count(&*session, table, filter).await, 1);
    }
}

#[tokio::test]
async fn numbers_are_left_out_unless_asked() {
    let (_file, session) = connect().await;

    let matched = search(&*session, &request("42", MatchMode::Exact, false)).await;

    assert!(matched.is_empty());
}
