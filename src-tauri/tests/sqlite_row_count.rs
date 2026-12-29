//! Row counts for table tabs over a real SQLite file. No server needed.

#![cfg(feature = "contract-tests")]

use oxbow_lib::domain::{Cell, ConnectionConfig, EngineKind, TableView, TlsMode};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::sqlite::SqliteConnector;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::edits::key_filter;
use oxbow_lib::sessions::{TableTarget, count_rows};
use tempfile::NamedTempFile;

const ENGINE: EngineKind = EngineKind::Sqlite;

/// A fresh file with `numbers (n, label)` holding 1 to 500.
async fn connect() -> (NamedTempFile, Box<dyn Session>) {
    let file = NamedTempFile::new().unwrap();
    let config = ConnectionConfig {
        id: "it-sqlite-row-count".into(),
        name: "Integration SQLite row count".into(),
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
        "CREATE TABLE numbers (n integer PRIMARY KEY, label text)",
        "WITH RECURSIVE seq (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 500) \
         INSERT INTO numbers SELECT n, 'row ' || n FROM seq",
    ] {
        session
            .execute(sql, &[], &RecordingSink::default())
            .await
            .unwrap_or_else(|error| panic!("{sql} failed: {error}"));
    }
    (file, session)
}

async fn count(session: &dyn Session, filter: Option<&str>) -> u64 {
    let view = TableView {
        sort: Vec::new(),
        filter: filter.map(Into::into),
    };
    count_rows(
        session,
        ENGINE,
        TableTarget {
            schema: "main",
            table: "numbers",
            view: &view,
        },
        None,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn a_count_without_a_filter_counts_every_row() {
    let (_file, session) = connect().await;

    assert_eq!(count(&*session, None).await, 500);
}

#[tokio::test]
async fn a_count_with_a_filter_counts_the_rows_the_pages_show() {
    let (_file, session) = connect().await;

    assert_eq!(
        count(&*session, Some("n % 10 = 0 -- every tenth")).await,
        50
    );
}

#[tokio::test]
async fn a_row_key_filter_selects_exactly_that_row() {
    let (_file, session) = connect().await;
    session
        .execute(
            r"UPDATE numbers SET label = 'it''s a \ path' WHERE n = 7",
            &[],
            &RecordingSink::default(),
        )
        .await
        .unwrap();
    let key = vec![
        ("n".to_owned(), Cell::Int(7)),
        ("label".to_owned(), Cell::Text(r"it's a \ path".into())),
    ];
    let filter = key_filter(ENGINE, &[key.as_slice()]).unwrap();

    assert_eq!(count(&*session, Some(&filter)).await, 1, "{filter}");
}
