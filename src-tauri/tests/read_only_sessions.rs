//! Read-only connections against the compose databases and a SQLite file: every engine opens the session in
//! its own read-only mode, so a write fails on the server even without Oxbow's statement check. Run with:
//!
//! `cargo test --all-features --test read_only_sessions -- --ignored` (MariaDB: `OXBOW_MYSQL_TARGET=mariadb`)

#![cfg(feature = "contract-tests")]

mod mysql_target;

use oxbow_lib::domain::{ConnectionConfig, DriverError, EngineKind, TlsMode};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::sqlite::SqliteConnector;
use oxbow_lib::drivers::{Connector, Session};

const PASSWORD: &str = "oxbow";

fn config(engine: EngineKind, port: u16, read_only: bool) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-read-only".into(),
        name: "Integration read only".into(),
        engine,
        host: "localhost".into(),
        port,
        user: "oxbow".into(),
        database: Some("oxbow".into()),
        tls: TlsMode::Prefer,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only,
    }
}

async fn run(session: &dyn Session, sql: &str) -> Result<(), DriverError> {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .map(drop)
}

/// Creates `table` on a writable session, writes on a read-only one, and drops the table.
async fn writes_fail_on_a_read_only_session(
    connector: &dyn Connector,
    engine: EngineKind,
    port: u16,
    table: &str,
) {
    let writable = connector
        .connect(&config(engine, port, false), Some(PASSWORD))
        .await
        .expect("the integration database is reachable");
    run(&*writable, &format!("DROP TABLE IF EXISTS {table}"))
        .await
        .unwrap();
    run(&*writable, &format!("CREATE TABLE {table} (id int)"))
        .await
        .unwrap();
    let read_only = connector
        .connect(&config(engine, port, true), Some(PASSWORD))
        .await
        .expect("a read-only session opens");

    let insert = run(&*read_only, &format!("INSERT INTO {table} VALUES (1)")).await;
    let in_transaction = async {
        run(&*read_only, "BEGIN").await?;
        let result = run(&*read_only, &format!("INSERT INTO {table} VALUES (2)")).await;
        run(&*read_only, "ROLLBACK").await?;
        result
    }
    .await;
    let select = run(&*read_only, &format!("SELECT * FROM {table}")).await;

    run(&*writable, &format!("DROP TABLE {table}"))
        .await
        .unwrap();
    assert!(
        matches!(insert, Err(DriverError::Query { .. })),
        "{insert:?}"
    );
    assert!(
        matches!(in_transaction, Err(DriverError::Query { .. })),
        "{in_transaction:?}"
    );
    assert_eq!(select, Ok(()));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_postgres_read_only_session_refuses_writes() {
    writes_fail_on_a_read_only_session(
        &PostgresConnector::new(),
        EngineKind::Postgres,
        54329,
        "it_read_only_pg",
    )
    .await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose), or MariaDB with OXBOW_MYSQL_TARGET=mariadb"]
async fn a_mysql_read_only_session_refuses_writes() {
    writes_fail_on_a_read_only_session(
        &mysql_target::connector(),
        mysql_target::engine(),
        mysql_target::port(),
        "it_read_only_my",
    )
    .await;
}

#[tokio::test]
async fn a_sqlite_read_only_session_refuses_writes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("read-only.sqlite");
    std::fs::write(&path, b"").unwrap();
    let file = ConnectionConfig {
        engine: EngineKind::Sqlite,
        host: String::new(),
        port: 0,
        user: String::new(),
        database: Some(path.to_string_lossy().into_owned()),
        tls: TlsMode::Disable,
        ..config(EngineKind::Sqlite, 0, false)
    };
    let writable = SqliteConnector::new().connect(&file, None).await.unwrap();
    run(&*writable, "CREATE TABLE items (id int)")
        .await
        .unwrap();
    let read_only = ConnectionConfig {
        read_only: true,
        ..file
    };
    let session = SqliteConnector::new()
        .connect(&read_only, None)
        .await
        .expect("the file opens read only");

    let insert = run(&*session, "INSERT INTO items VALUES (1)").await;
    let select = run(&*session, "SELECT * FROM items").await;

    assert!(
        matches!(insert, Err(DriverError::Query { .. })),
        "{insert:?}"
    );
    assert_eq!(select, Ok(()));
}
