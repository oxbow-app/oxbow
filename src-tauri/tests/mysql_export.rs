//! Exports against a real MySQL on `localhost:33069` (user, password and database `oxbow`): a table with
//! tricky values goes to every format in a temp dir; CSV, JSON, JSON Lines and Excel are read back, and the
//! SQL export (backtick identifiers, backslash-escaped strings, `X'..'` bytes) is run into a copy of the table
//! that must equal the original. Run with the server up:
//!
//! `cargo test --all-features --test mysql_export -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

mod export_support;

use oxbow_lib::domain::{Cell, ConnectionConfig, EngineKind, TlsMode};
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::export::{CsvDelimiter, ExportFormat, ExportOptions};
use serde_json::{Value, json};

use export_support::{
    FORMATS, cell, export_query_to_csv, export_table_to_file, options_targeting, parse_csv, rows,
    run, sheet_cells, sheet_xml,
};

const PASSWORD: &str = "oxbow";
const SCHEMA: &str = "oxbow";

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-export".into(),
        name: "Integration export".into(),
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
    }
}

async fn connect() -> Box<dyn Session> {
    mysql_target::connector()
        .connect(&config(), Some(PASSWORD))
        .await
        .expect("the integration database is reachable")
}

const COLUMNS: &str = "id BIGINT PRIMARY KEY, label TEXT, amount DECIMAL(30, 2), doc JSON, raw BLOB, \
                       born DATE, seen DATETIME(3), flag BOOLEAN, path VARCHAR(40)";

/// Three rows: one with every tricky value, one mostly NULL, one with empty values and a big integer.
/// MySQL reads backslash escapes in string literals, so `\n` here is a newline and `\\` one backslash.
async fn create_table(session: &dyn Session, table: &str) {
    run(session, &format!("DROP TABLE IF EXISTS {table}")).await;
    run(
        session,
        &format!("CREATE TABLE {table} ({COLUMNS}) DEFAULT CHARSET = utf8mb4"),
    )
    .await;
    run(
        session,
        &format!(
            r#"INSERT INTO {table} VALUES
            (1, 'say "hi", ok; it''s', 12345678901234567890.50,
             '{{"a": 1234567890123456789, "b": [1, 2]}}', X'00abff', '2026-10-21',
             '2026-10-21 01:56:09.500', TRUE, 'C:\\dir\\file'),
            (2, 'line1\nline2\r\nñandú 🦀 <&>', NULL, NULL, NULL, NULL, NULL, NULL, NULL),
            (9007199254740993, '', -1.50, '[]', X'', '1999-12-31', NULL, FALSE, '')"#
        ),
    )
    .await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_table_exports_to_every_format() {
    let session = connect().await;
    let table = "export_it_formats";
    create_table(session.as_ref(), table).await;
    let dir = tempfile::tempdir().unwrap();
    let options = options_targeting(SCHEMA, "export_it_formats_copy");

    for (format, extension) in FORMATS {
        let (path, written) = export_table_to_file(
            session.as_ref(),
            EngineKind::MySql,
            SCHEMA,
            table,
            format,
            extension,
            &options,
            dir.path(),
        )
        .await;

        assert_eq!(written, 3, "{format:?}");
        assert!(std::fs::metadata(&path).unwrap().len() > 0, "{format:?}");
    }
    let names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), FORMATS.len(), "no temp files left: {names:?}");
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn semicolon_csv_reads_back_with_nulls_and_empty_strings_apart() {
    let session = connect().await;
    let table = "export_it_csv";
    create_table(session.as_ref(), table).await;
    let dir = tempfile::tempdir().unwrap();
    let options = ExportOptions {
        delimiter: CsvDelimiter::Semicolon,
        ..ExportOptions::default()
    };

    let (path, _) = export_table_to_file(
        session.as_ref(),
        EngineKind::MySql,
        SCHEMA,
        table,
        ExportFormat::Csv,
        "csv",
        &options,
        dir.path(),
    )
    .await;

    let records = parse_csv(&std::fs::read_to_string(&path).unwrap(), ';');
    let text = |row: usize, col: usize| records[row][col].text.as_str();
    assert_eq!(records.len(), 4);
    assert_eq!(text(0, 8), "path");
    assert_eq!(text(1, 1), r#"say "hi", ok; it's"#);
    assert_eq!(text(1, 2), "12345678901234567890.50");
    assert_eq!(text(1, 4), "00abff");
    assert_eq!(text(1, 8), r"C:\dir\file");
    assert_eq!(text(2, 1), "line1\nline2\r\nñandú 🦀 <&>");
    assert_eq!((text(2, 2), records[2][2].quoted), ("", false));
    assert_eq!(text(3, 0), "9007199254740993");
    assert_eq!((text(3, 1), records[3][1].quoted), ("", true));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn json_and_json_lines_read_back_with_their_types() {
    let session = connect().await;
    let table = "export_it_json";
    create_table(session.as_ref(), table).await;
    let dir = tempfile::tempdir().unwrap();
    let options = ExportOptions::default();
    let export = |format, extension| {
        export_table_to_file(
            session.as_ref(),
            EngineKind::MySql,
            SCHEMA,
            table,
            format,
            extension,
            &options,
            dir.path(),
        )
    };

    let (json_path, _) = export(ExportFormat::Json, "json").await;
    let (lines_path, _) = export(ExportFormat::JsonLines, "jsonl").await;

    let json_text = std::fs::read_to_string(&json_path).unwrap();
    let parsed: Value = serde_json::from_str(&json_text).unwrap();
    let first = &parsed[0];
    assert_eq!(first["id"], json!(1));
    assert_eq!(first["amount"], json!("12345678901234567890.50"));
    if mysql_target::is_mariadb() {
        // MariaDB's JSON is a LONGTEXT with a `json_valid` check, and a result's metadata cannot tell it
        // from any other text, so it is exported as a string.
        assert_eq!(
            first["doc"],
            json!(r#"{"a": 1234567890123456789, "b": [1, 2]}"#)
        );
    } else {
        assert_eq!(first["doc"]["b"], json!([1, 2]), "JSON is embedded as JSON");
    }
    assert!(
        json_text.contains("1234567890123456789"),
        "every digit survives"
    );
    assert_eq!(first["raw"], json!("00abff"));
    assert_eq!(first["born"], json!("2026-10-21"));
    assert_eq!(first["path"], json!(r"C:\dir\file"));
    assert_eq!(parsed[1]["amount"], Value::Null);
    assert_eq!(parsed[1]["label"], json!("line1\nline2\r\nñandú 🦀 <&>"));
    assert_eq!(
        parsed[2]["id"],
        json!("9007199254740993"),
        "a big int stays a string"
    );
    assert_eq!(parsed[2]["raw"], json!(""));

    let lines: Vec<Value> = std::fs::read_to_string(&lines_path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines, parsed.as_array().unwrap().clone());
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn excel_reads_back_with_numbers_and_text() {
    let session = connect().await;
    let table = "export_it_xlsx";
    create_table(session.as_ref(), table).await;
    let dir = tempfile::tempdir().unwrap();

    let (path, _) = export_table_to_file(
        session.as_ref(),
        EngineKind::MySql,
        SCHEMA,
        table,
        ExportFormat::Xlsx,
        "xlsx",
        &ExportOptions::default(),
        dir.path(),
    )
    .await;

    let xml = sheet_xml(&path);
    let cells = sheet_cells(&xml);
    assert_eq!(xml.matches("<row ").count(), 4, "a header and three rows");
    assert_eq!(cell(&cells, "A1"), Some("id"));
    assert_eq!(cell(&cells, "A2"), Some("1"));
    assert_eq!(cell(&cells, "B2"), Some(r#"say "hi", ok; it's"#));
    assert_eq!(cell(&cells, "C2"), Some("12345678901234567890.50"));
    assert_eq!(cell(&cells, "C4"), Some("-1.5"));
    assert_eq!(cell(&cells, "B3"), Some("line1\nline2\r\nñandú 🦀 <&>"));
    assert_eq!(cell(&cells, "C3"), None, "NULL is an empty cell");
    assert_eq!(cell(&cells, "A4"), Some("9007199254740993"));
    assert_eq!(cell(&cells, "I2"), Some(r"C:\dir\file"));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_sql_export_recreates_the_rows() {
    let session = connect().await;
    let table = "export_it_sql";
    let copy = "export_it_sql_copy";
    create_table(session.as_ref(), table).await;
    run(session.as_ref(), &format!("DROP TABLE IF EXISTS {copy}")).await;
    run(
        session.as_ref(),
        &format!("CREATE TABLE {copy} ({COLUMNS}) DEFAULT CHARSET = utf8mb4"),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();

    let (path, _) = export_table_to_file(
        session.as_ref(),
        EngineKind::MySql,
        SCHEMA,
        table,
        ExportFormat::Sql,
        "sql",
        &options_targeting(SCHEMA, copy),
        dir.path(),
    )
    .await;
    let sql = std::fs::read_to_string(&path).unwrap();
    assert!(sql.starts_with("INSERT INTO `oxbow`.`export_it_sql_copy` (`id`, `label`"));
    for statement in sql.split(";\n").filter(|s| !s.trim().is_empty()) {
        run(session.as_ref(), statement).await;
    }

    let original = rows(
        session.as_ref(),
        &format!("SELECT * FROM {table} ORDER BY id"),
    )
    .await;
    let copied = rows(
        session.as_ref(),
        &format!("SELECT * FROM {copy} ORDER BY id"),
    )
    .await;
    assert_eq!(copied, original);
    assert!(matches!(copied[0][8], Cell::Text(ref path) if path == r"C:\dir\file"));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_re_run_streams_far_more_rows_than_the_buffer_cap() {
    let session = connect().await;
    let dir = tempfile::tempdir().unwrap();
    let sql = "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 60000) \
               SELECT i, MD5(i) FROM n";
    // MariaDB names the recursion limit `max_recursive_iterations`.
    run(
        session.as_ref(),
        mysql_target::pick(
            "SET SESSION cte_max_recursion_depth = 100000",
            "SET SESSION max_recursive_iterations = 100000",
        ),
    )
    .await;

    let (path, written) = export_query_to_csv(session.as_ref(), sql, dir.path()).await;

    assert_eq!(written, 60_000);
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.lines().count(), 60_001);
    assert!(text.lines().last().unwrap().starts_with("60000,"));
}
