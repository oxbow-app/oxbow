//! Backup and restore of real SQLite files: a database is backed up, the file restored into a new empty
//! database, and the two compared: the statements that recreate them and every table's rows.

#![cfg(feature = "contract-tests")]

mod backup_support;

use oxbow_lib::backup::{BackupError, BackupServiceError};
use oxbow_lib::domain::{BackupScope, Cell, ConnectionConfig, EngineKind, TlsMode};
use oxbow_lib::drivers::sqlite::SqliteConnector;
use oxbow_lib::drivers::{Connector, Session};
use tempfile::TempDir;

use backup_support::{backup, plan, read_backup, restore, rows, run, run_script, table_rows};

const ENGINE: EngineKind = EngineKind::Sqlite;

/// Rows of the large table: enough text to need many `INSERT` statements and several pieces of the file.
const BIG_ROWS: usize = 60_000;

/// Tables that reference each other, numbering that ran past the rows left, a trigger with a body of
/// several statements, a virtual table, and values whose type is their own, not their column's.
const FIXTURE_SQL: &str = r#"
PRAGMA user_version = 7;
CREATE TABLE customers (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL CHECK (length(name) > 0),
  email TEXT UNIQUE COLLATE NOCASE,
  slug TEXT GENERATED ALWAYS AS (lower(replace(name, ' ', '-'))) STORED,
  initial TEXT AS (substr(name, 1, 1)),
  favorite_order INTEGER REFERENCES orders (no)
);
CREATE TABLE orders (
  no INTEGER PRIMARY KEY,
  customer_id INTEGER NOT NULL REFERENCES customers (id) ON DELETE CASCADE,
  quantity INTEGER NOT NULL DEFAULT 1,
  placed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX orders_by_customer ON orders (customer_id) WHERE quantity > 1;
CREATE TABLE "Odd ""Name" ("Id" PRIMARY KEY, "select", anything) WITHOUT ROWID;
CREATE TABLE big (id INTEGER PRIMARY KEY, body TEXT NOT NULL);
CREATE TABLE log (note TEXT);
CREATE VIEW top_customers AS SELECT id FROM base_customers;
CREATE VIEW base_customers AS SELECT id, name FROM customers;
CREATE TRIGGER orders_logged AFTER INSERT ON orders
BEGIN
  INSERT INTO log VALUES ('order ' || NEW.no);
  UPDATE customers SET favorite_order = NEW.no WHERE id = NEW.customer_id AND favorite_order IS NULL;
END;
CREATE VIRTUAL TABLE notes USING fts5 (body);

INSERT INTO customers (name, email) VALUES
  ('Ann O''Brien', 'ANN@example.com'),
  ('Line
break \ backslash', NULL),
  ('日本語 ñ 😀', 'x@example.com'),
  ('Gone', 'gone@example.com');
DELETE FROM customers WHERE name = 'Gone';
INSERT INTO orders (customer_id, quantity, placed_at) VALUES
  (1, 3, '2026-03-01 10:00:00'), (1, 1, '2026-03-02 23:59:59'), (3, 7, '1999-12-31 00:00:01');
INSERT INTO "Odd ""Name" VALUES
  (1, 'text', X'00ff10'),
  ('two', 0.1, 1e300),
  (X'03', NULL, -9223372036854775808),
  (4.5, '', 9007199254740993),
  (5, 'it''s', X'');
INSERT INTO notes VALUES ('searchable text');
WITH RECURSIVE numbers (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM numbers WHERE n < 60000)
INSERT INTO big SELECT n, hex(randomblob(96)) || char(10) || '''' || n FROM numbers;
"#;

fn config(path: &std::path::Path, read_only: bool) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-sqlite-backup".into(),
        name: "Integration SQLite".into(),
        engine: ENGINE,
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
        read_only,
    }
}

/// Opens `name` in `dir`, creating it empty first.
async fn open(dir: &TempDir, name: &str) -> Box<dyn Session> {
    let path = dir.path().join(name);
    if !path.exists() {
        std::fs::write(&path, b"").unwrap();
    }
    SqliteConnector::new()
        .connect(&config(&path, false), None)
        .await
        .unwrap()
}

async fn source(dir: &TempDir) -> Box<dyn Session> {
    let session = open(dir, "source.sqlite").await;
    run_script(session.as_ref(), ENGINE, FIXTURE_SQL).await;
    session
}

#[tokio::test]
async fn a_backup_restored_into_an_empty_file_is_the_same_database() {
    let dir = TempDir::new().unwrap();
    let original = source(&dir).await;
    let path = dir.path().join("backup.sql.gz");
    let scope = BackupScope::default();

    let contents = backup(original.as_ref(), &scope, &path).await;

    let copy = open(&dir, "copy.sqlite").await;
    assert_eq!(copy.relation_count().await.unwrap(), 0);
    restore(copy.as_ref(), ENGINE, &path)
        .await
        .unwrap_or_else(|error| panic!("the restore failed: {error:?}"));

    let (before, after) = (
        plan(original.as_ref(), &scope).await,
        plan(copy.as_ref(), &scope).await,
    );
    assert_eq!(after.before_data, before.before_data);
    assert_eq!(after.after_data, before.after_data);
    assert_eq!(after.tables, before.tables);
    let original_rows = table_rows(original.as_ref(), &scope).await;
    assert_eq!(table_rows(copy.as_ref(), &scope).await, original_rows);

    let big = original_rows
        .iter()
        .find(|(name, _)| name == "big")
        .expect("the large table is in the backup");
    assert_eq!(big.1.len(), BIG_ROWS);
    assert_eq!(
        contents.rows,
        original_rows
            .iter()
            .map(|(_, rows)| rows.len() as u64)
            .sum::<u64>()
    );
    // The trigger did not fire while the rows went in, the numbering goes on past the deleted row, and
    // foreign keys are checked again.
    assert_eq!(
        rows(copy.as_ref(), "SELECT count(*) FROM log").await,
        [vec![Cell::Int(3)]]
    );
    run(
        copy.as_ref(),
        "INSERT INTO customers (name) VALUES ('Next')",
    )
    .await;
    assert_eq!(
        rows(
            copy.as_ref(),
            "SELECT id, slug FROM customers WHERE name = 'Next'"
        )
        .await,
        [vec![Cell::Int(5), Cell::Text("next".into())]]
    );
    assert_eq!(
        rows(copy.as_ref(), "PRAGMA foreign_keys").await,
        [vec![Cell::Int(1)]]
    );
    assert_eq!(
        rows(copy.as_ref(), "PRAGMA user_version").await,
        [vec![Cell::Int(7)]]
    );
}

#[tokio::test]
async fn a_virtual_table_is_named_as_left_out() {
    let dir = TempDir::new().unwrap();
    let original = source(&dir).await;
    let path = dir.path().join("backup.sql.gz");

    let contents = backup(original.as_ref(), &BackupScope::default(), &path).await;

    let named: Vec<(&str, &str)> = contents
        .not_exported
        .iter()
        .map(|item| (item.kind.as_str(), item.name.as_str()))
        .collect();
    assert_eq!(named, [("virtual table", "notes")]);
    let text = read_backup(&path);
    assert!(text.contains("--   virtual table notes: "));
    assert!(
        !text.contains("notes_data"),
        "its shadow tables stay out too"
    );
}

#[tokio::test]
async fn the_backup_holds_the_moment_it_started() {
    let dir = TempDir::new().unwrap();
    let original = source(&dir).await;
    let writer = open(&dir, "source.sqlite").await;
    let scope = BackupScope::default();

    original.begin_backup().await.unwrap();
    run(
        writer.as_ref(),
        "INSERT INTO log VALUES ('after the snapshot')",
    )
    .await;
    let plan = original.backup_plan(&scope).await.unwrap();
    let log = plan
        .tables
        .iter()
        .find(|table| table.name == "log")
        .unwrap();
    let seen = rows(original.as_ref(), &log.select).await;
    original.end_backup().await.unwrap();

    assert_eq!(seen.len(), 3);
    assert_eq!(
        rows(original.as_ref(), "SELECT count(*) FROM log").await,
        [vec![Cell::Int(4)]]
    );
}

#[tokio::test]
async fn a_read_only_file_can_be_backed_up() {
    let dir = TempDir::new().unwrap();
    drop(source(&dir).await);
    let read_only = SqliteConnector::new()
        .connect(&config(&dir.path().join("source.sqlite"), true), None)
        .await
        .unwrap();
    let path = dir.path().join("backup.sql.gz");

    let contents = backup(read_only.as_ref(), &BackupScope::default(), &path).await;

    assert_eq!(contents.tables, 5);
}

#[tokio::test]
async fn a_restore_that_fails_leaves_the_file_empty() {
    let dir = TempDir::new().unwrap();
    let target = open(&dir, "target.sqlite").await;
    let path = dir.path().join("broken.sql");
    std::fs::write(
        &path,
        "BEGIN TRANSACTION;\nCREATE TABLE a (id INTEGER PRIMARY KEY);\nINSERT INTO a VALUES (1);\nCOMMIT;\n\
         INSERT INTO a VALUES (1);\n",
    )
    .unwrap();

    let error = restore(target.as_ref(), ENGINE, &path).await.unwrap_err();

    let BackupServiceError::Backup(BackupError::RestoreFailed {
        statement,
        rolled_back,
        ..
    }) = error
    else {
        panic!("{error:?}");
    };
    assert_eq!(statement, 3);
    assert!(rolled_back);
    assert_eq!(target.relation_count().await.unwrap(), 0);
}

#[tokio::test]
async fn there_is_no_other_database_to_create() {
    let dir = TempDir::new().unwrap();
    let session = open(&dir, "only.sqlite").await;

    assert!(session.create_database("other").await.is_err());
}
