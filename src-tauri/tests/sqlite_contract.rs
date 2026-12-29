//! The driver contract, types, statements and schema against real SQLite files in a temporary folder. No
//! server needed, so these run in every `cargo test --all-features`.

#![cfg(feature = "contract-tests")]

use std::path::PathBuf;
use std::time::Duration;

use oxbow_lib::domain::{
    Cell, ColumnIdentity, ConnectionConfig, DriverError, EngineKind, ReferentialAction, TableKind,
    TlsMode, TriggerEvent, TriggerTiming,
};
use oxbow_lib::drivers::contract::{self, RecordingSink, SinkEvent};
use oxbow_lib::drivers::sqlite::SqliteConnector;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::sql::{StatementKind, classify_statement, split_statements};

/// Far more rows than any test reads, streamed one by one rather than materialized.
const LONG: &str = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 200000000) SELECT i FROM n";
/// 2,000 rows: more than one batch, so a stop leaves some undelivered.
const SHORT: &str = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000) SELECT i FROM n";

/// A database file that goes away with the test.
struct TestFile(PathBuf);

impl TestFile {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("oxbow-sqlite-{name}-{}.db", std::process::id()));
        std::fs::write(&path, b"").expect("the temporary folder is writable");
        Self(path)
    }
}

impl Drop for TestFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn config(path: &std::path::Path) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-sqlite".into(),
        name: "Integration SQLite".into(),
        engine: EngineKind::Sqlite,
        host: String::new(),
        port: 0,
        user: String::new(),
        database: Some(path.to_string_lossy().into_owned()),
        tls: TlsMode::Disable,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    }
}

async fn connect(file: &TestFile) -> Box<dyn Session> {
    SqliteConnector::new()
        .connect(&config(&file.0), None)
        .await
        .expect("the file opens")
}

async fn run(session: &dyn Session, sql: &str) -> Vec<Vec<Cell>> {
    let sink = RecordingSink::default();
    session
        .execute(sql, &[], &sink)
        .await
        .expect("the statement runs");
    sink.events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect()
}

#[tokio::test]
async fn honors_the_driver_contract() {
    let file = TestFile::new("contract");
    let session = connect(&file).await;

    contract::assert_session_contract(session.as_ref(), SHORT, 2000, LONG).await;
}

#[tokio::test]
async fn a_missing_file_fails_and_is_not_created() {
    let path = std::env::temp_dir().join(format!("oxbow-sqlite-missing-{}.db", std::process::id()));

    let result = SqliteConnector::new().connect(&config(&path), None).await;

    assert!(matches!(
        result.err(),
        Some(DriverError::DatabaseNotFound { .. })
    ));
    assert!(!path.exists());
}

#[tokio::test]
async fn a_file_that_is_not_a_database_fails_on_connect() {
    let file = TestFile::new("not-a-database");
    std::fs::write(&file.0, vec![b'x'; 4096]).unwrap();

    let result = SqliteConnector::new().connect(&config(&file.0), None).await;

    assert!(matches!(result.err(), Some(DriverError::Query { .. })));
}

#[tokio::test]
async fn values_map_by_storage_and_declared_type() {
    let file = TestFile::new("types");
    let session = connect(&file).await;
    run(
        session.as_ref(),
        "CREATE TABLE t (i INTEGER, r REAL, s TEXT, b BLOB, f BOOLEAN, d DATE, n NUMERIC, j JSON, e)",
    )
    .await;
    run(
        session.as_ref(),
        "INSERT INTO t VALUES (1, 1.5, 'x', X'00ff', 1, '2026-11-01', '1.50x', '{\"a\":1}', NULL)",
    )
    .await;

    let rows = run(session.as_ref(), "SELECT * FROM t").await;

    assert_eq!(
        rows[0],
        vec![
            Cell::Int(1),
            Cell::Float(1.5),
            Cell::Text("x".into()),
            Cell::Bytes(vec![0, 255]),
            Cell::Bool(true),
            Cell::Date("2026-11-01".into()),
            Cell::Decimal("1.50x".into()),
            Cell::Json("{\"a\":1}".into()),
            Cell::Null,
        ]
    );
}

#[tokio::test]
async fn a_row_change_reports_its_rows_and_parameters_bind_in_order() {
    let file = TestFile::new("changes");
    let session = connect(&file).await;
    run(
        session.as_ref(),
        "CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT)",
    )
    .await;

    let summary = session
        .execute(
            "INSERT INTO t (id, name) VALUES (?1, ?2), (?3, ?4)",
            &[
                Cell::Int(1),
                Cell::Text("a".into()),
                Cell::Int(2),
                Cell::Text("b".into()),
            ],
            &RecordingSink::default(),
        )
        .await
        .unwrap();
    let schema_change = session
        .execute("CREATE INDEX i ON t (name)", &[], &RecordingSink::default())
        .await
        .unwrap();

    assert_eq!(summary.rows_affected, Some(2));
    assert_eq!(schema_change.rows_affected, None);
}

#[tokio::test]
async fn a_syntax_error_is_a_query_error() {
    let file = TestFile::new("syntax");
    let session = connect(&file).await;

    let result = session
        .execute("SELEC 1", &[], &RecordingSink::default())
        .await;

    assert!(matches!(result.err(), Some(DriverError::Query { .. })));
}

#[tokio::test]
async fn a_statement_past_its_timeout_reports_the_timeout() {
    let file = TestFile::new("timeout");
    let session = connect(&file).await;

    let result = session
        .execute_with_timeout(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT count(*) FROM n",
            &[],
            &RecordingSink::default(),
            Some(Duration::from_millis(100)),
        )
        .await;

    assert!(matches!(result.err(), Some(DriverError::TimedOut { .. })));
}

#[tokio::test]
async fn a_read_only_transaction_refuses_writes_and_ends_with_the_rollback() {
    let file = TestFile::new("read-only");
    let session = connect(&file).await;
    run(session.as_ref(), "CREATE TABLE t (a)").await;

    run(session.as_ref(), "START TRANSACTION READ ONLY").await;
    let write = session
        .execute("INSERT INTO t VALUES (1)", &[], &RecordingSink::default())
        .await;
    let schema = session
        .execute("DROP TABLE t", &[], &RecordingSink::default())
        .await;
    run(session.as_ref(), "ROLLBACK").await;
    run(session.as_ref(), "INSERT INTO t VALUES (2)").await;

    assert!(matches!(write.err(), Some(DriverError::Query { .. })));
    assert!(matches!(schema.err(), Some(DriverError::Query { .. })));
    assert_eq!(
        run(session.as_ref(), "SELECT a FROM t").await,
        vec![vec![Cell::Int(2)]]
    );
}

#[tokio::test]
async fn result_columns_name_the_table_column_they_read() {
    let file = TestFile::new("sources");
    let session = connect(&file).await;
    run(session.as_ref(), "CREATE TABLE t (a TEXT)").await;
    let sink = RecordingSink::default();

    session
        .execute("SELECT a AS renamed, 1 AS computed FROM t", &[], &sink)
        .await
        .unwrap();

    let Some(SinkEvent::Columns(columns)) = sink.events().into_iter().next() else {
        panic!("columns come first");
    };
    let source = columns[0]
        .source
        .as_ref()
        .expect("a table column has a source");
    assert_eq!(columns[0].name, "renamed");
    assert_eq!((source.table.as_str(), source.column.as_str()), ("t", "a"));
    assert_eq!(columns[1].source, None);
}

#[tokio::test]
async fn the_structure_shows_keys_indexes_triggers_and_generated_columns() {
    let file = TestFile::new("structure");
    let session = connect(&file).await;
    for sql in [
        "CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE)",
        "CREATE TABLE books (id INTEGER PRIMARY KEY, author_id INTEGER REFERENCES authors ON DELETE CASCADE, \
         title TEXT DEFAULT 'x', upper_title TEXT GENERATED ALWAYS AS (upper(title)) STORED)",
        "CREATE INDEX books_title ON books (title DESC) WHERE title IS NOT NULL",
        "CREATE TRIGGER books_touch AFTER UPDATE ON books BEGIN SELECT 1; END",
        "CREATE VIEW titles AS SELECT title FROM books",
    ] {
        run(session.as_ref(), sql).await;
    }

    let tree = session.schema().await.unwrap();
    let books = session.table_structure("main", "books").await.unwrap();
    let authors = session.table_structure("main", "authors").await.unwrap();
    let view = session.table_structure("main", "titles").await.unwrap();
    let diagram = session.schema_diagram("main").await.unwrap();

    assert_eq!(tree.schemas[0].name, "main");
    assert_eq!(tree.schemas[0].tables.len(), 3);
    assert_eq!(
        books.columns[0].identity,
        Some(ColumnIdentity::AutoIncrement)
    );
    assert_eq!(books.columns[2].default.as_deref(), Some("'x'"));
    assert_eq!(
        books.columns[3]
            .generated
            .as_ref()
            .map(|g| (g.expression.as_str(), g.stored)),
        Some(("upper(title)", true))
    );
    let key = &books.foreign_keys[0];
    assert_eq!(key.referenced_table, "authors");
    assert_eq!(key.referenced_columns, ["id"]);
    assert_eq!(key.on_delete, ReferentialAction::Cascade);
    assert_eq!(books.indexes[0].columns, ["title DESC"]);
    assert_eq!(
        books.indexes[0].predicate.as_deref(),
        Some("title IS NOT NULL")
    );
    assert_eq!(books.triggers[0].timing, TriggerTiming::After);
    assert_eq!(books.triggers[0].events, [TriggerEvent::Update]);
    assert!(books.ddl.contains("CREATE INDEX books_title"));
    assert_eq!(authors.referenced_by[0].table, "books");
    assert_eq!(authors.uniques[0].columns, ["name"]);
    assert_eq!(view.kind, TableKind::View);
    assert_eq!(
        view.view_definition.as_deref(),
        Some("SELECT title FROM books")
    );
    assert_eq!(diagram.tables.len(), 3);
    assert_eq!(diagram.foreign_keys.len(), 1);
}

// Windows does not let a file go while it is open, so there the session cannot lose it this way.
#[cfg(unix)]
#[tokio::test]
async fn a_lost_file_fails_the_ping() {
    let file = TestFile::new("ping");
    let session = connect(&file).await;
    session.ping().await.expect("the file is there");

    std::fs::remove_file(&file.0).unwrap();

    assert!(matches!(
        session.ping().await.err(),
        Some(DriverError::ConnectionLost { .. })
    ));
}

#[test]
fn a_trigger_body_stays_one_statement() {
    let script = "CREATE TRIGGER t AFTER INSERT ON a BEGIN UPDATE b SET c = CASE WHEN 1 THEN 2 END; DELETE FROM d; END; SELECT 1";

    assert_eq!(split_statements(EngineKind::Sqlite, script).len(), 2);
}

#[test]
fn statements_that_reach_past_the_database_are_refused_as_reads() {
    for sql in [
        "ATTACH DATABASE '/tmp/x.db' AS x",
        "DETACH DATABASE x",
        "PRAGMA writable_schema = ON",
        "VACUUM INTO '/tmp/copy.db'",
        "SELECT load_extension('evil')",
        "SELECT writefile('/tmp/x', 'y')",
    ] {
        assert!(
            classify_statement(EngineKind::Sqlite, sql).is_err(),
            "{sql}"
        );
    }
    assert_eq!(
        classify_statement(EngineKind::Sqlite, "SELECT [a b] FROM `t`"),
        Ok(StatementKind::Read)
    );
}
