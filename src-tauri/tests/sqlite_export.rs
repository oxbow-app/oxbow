//! Exports from a real SQLite file in every format, and the SQL format run back into a new table.

#![cfg(feature = "contract-tests")]

#[expect(dead_code, reason = "this file uses only part of the shared helpers")]
mod export_support;

use oxbow_lib::domain::{Cell, ConnectionConfig, EngineKind, TlsMode};
use oxbow_lib::drivers::sqlite::SqliteConnector;
use oxbow_lib::drivers::{Connector, Session};
use tempfile::{NamedTempFile, TempDir};

use export_support::{FORMATS, export_table_to_file, options_targeting, rows, run};

async fn connect() -> (NamedTempFile, Box<dyn Session>) {
    let file = NamedTempFile::new().unwrap();
    let config = ConnectionConfig {
        id: "it-sqlite-export".into(),
        name: "Integration SQLite".into(),
        engine: EngineKind::Sqlite,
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
    run(
        session.as_ref(),
        "CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT, data BLOB, ok BOOLEAN, price REAL)",
    )
    .await;
    run(
        session.as_ref(),
        "INSERT INTO items VALUES (1, 'it''s', X'00ff', 1, 1.5), (2, NULL, NULL, 0, NULL)",
    )
    .await;
    (file, session)
}

#[tokio::test]
async fn every_format_writes_every_row() {
    let (_file, session) = connect().await;
    let dir = TempDir::new().unwrap();

    for (format, extension) in FORMATS {
        let (path, written) = export_table_to_file(
            session.as_ref(),
            EngineKind::Sqlite,
            "main",
            "items",
            format,
            extension,
            &options_targeting("main", "items"),
            dir.path(),
        )
        .await;

        assert_eq!(written, 2, "{format:?}");
        assert!(std::fs::metadata(path).unwrap().len() > 0, "{format:?}");
    }
}

#[tokio::test]
async fn the_sql_format_runs_back_with_the_same_values() {
    let (_file, session) = connect().await;
    let dir = TempDir::new().unwrap();
    run(
        session.as_ref(),
        "CREATE TABLE copy (id INTEGER PRIMARY KEY, name TEXT, data BLOB, ok BOOLEAN, price REAL)",
    )
    .await;
    let (path, _) = export_table_to_file(
        session.as_ref(),
        EngineKind::Sqlite,
        "main",
        "items",
        oxbow_lib::export::ExportFormat::Sql,
        "sql",
        &options_targeting("main", "copy"),
        dir.path(),
    )
    .await;
    let script = std::fs::read_to_string(path).unwrap();

    for span in oxbow_lib::sql::split_statements(EngineKind::Sqlite, &script) {
        run(session.as_ref(), span.text(&script)).await;
    }

    let copied = rows(session.as_ref(), "SELECT * FROM copy ORDER BY id").await;
    assert_eq!(
        copied,
        rows(session.as_ref(), "SELECT * FROM items ORDER BY id").await
    );
    assert_eq!(copied[0][2], Cell::Bytes(vec![0, 255]));
}
