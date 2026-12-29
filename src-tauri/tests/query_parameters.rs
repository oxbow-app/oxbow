//! Query parameters written in the editor (`:name`, `?`) against every engine: the SQL is bound to the
//! engine's placeholders and the values go to the driver as real parameters, so strings, casts and limits work
//! as typed. Run with:
//!
//! `cargo test --all-features --test query_parameters -- --ignored` (MariaDB: `OXBOW_MYSQL_TARGET=mariadb`)

#![cfg(feature = "contract-tests")]

mod mysql_target;

use std::collections::HashMap;

use oxbow_lib::domain::{Cell, ConnectionConfig, EngineKind, TlsMode};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::sqlite::SqliteConnector;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::sql::bind_parameters;

const PASSWORD: &str = "oxbow";

fn config(engine: EngineKind, port: u16, database: String) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-query-parameters".into(),
        name: "Integration query parameters".into(),
        engine,
        host: "localhost".into(),
        port,
        user: "oxbow".into(),
        database: Some(database),
        tls: TlsMode::Prefer,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    }
}

async fn run(session: &dyn Session, sql: &str, params: &[Cell]) -> Vec<Vec<Cell>> {
    let sink = RecordingSink::default();
    session
        .execute(sql, params, &sink)
        .await
        .unwrap_or_else(|error| panic!("{sql} runs: {error}"));
    sink.events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect()
}

/// Binds `sql` for `engine` with `values` and runs it.
async fn run_bound(
    session: &dyn Session,
    engine: EngineKind,
    sql: &str,
    values: &[(&str, Cell)],
) -> Vec<Vec<Cell>> {
    let values: HashMap<String, Cell> = values
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect();
    let bound = bind_parameters(engine, sql, &values).expect("every parameter has a value");
    run(session, &bound.sql, &bound.params).await
}

/// Fills `table` and filters it with named and positional parameters, one of them in `LIMIT` and one next to a
/// string that looks like a parameter.
async fn parameters_filter_rows(session: &dyn Session, engine: EngineKind, table: &str) {
    run(session, &format!("DROP TABLE IF EXISTS {table}"), &[]).await;
    run(
        session,
        &format!("CREATE TABLE {table} (id int, name varchar(20))"),
        &[],
    )
    .await;
    run(
        session,
        &format!("INSERT INTO {table} VALUES (1, 'a'), (2, ':id'), (3, 'c'), (4, 'd')"),
        &[],
    )
    .await;

    let named = run_bound(
        session,
        engine,
        &format!(
            "SELECT name FROM {table} WHERE id >= :low AND name <> ':id' AND name <> :skip \
             ORDER BY id LIMIT :count"
        ),
        &[
            ("low", Cell::Int(1)),
            ("skip", Cell::Text("c".into())),
            ("count", Cell::Int(2)),
        ],
    )
    .await;

    run(session, &format!("DROP TABLE {table}"), &[]).await;
    assert_eq!(
        named,
        vec![vec![Cell::Text("a".into())], vec![Cell::Text("d".into())]],
        "{engine:?}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn postgres_binds_named_parameters_and_leaves_casts_alone() {
    let session = PostgresConnector::new()
        .connect(
            &config(EngineKind::Postgres, 54329, "oxbow".into()),
            Some(PASSWORD),
        )
        .await
        .expect("the integration database is reachable");

    parameters_filter_rows(
        session.as_ref(),
        EngineKind::Postgres,
        "it_query_parameters",
    )
    .await;
    let cast = run_bound(
        session.as_ref(),
        EngineKind::Postgres,
        "SELECT :v::int + 1",
        &[("v", Cell::Text("41".into()))],
    )
    .await;
    assert_eq!(cast, vec![vec![Cell::Int(42)]]);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 or MariaDB on localhost:33079 (docker compose)"]
async fn mysql_binds_named_and_question_mark_parameters() {
    let engine = mysql_target::engine();
    let session = mysql_target::connector()
        .connect(
            &config(engine, mysql_target::port(), "oxbow".into()),
            Some(PASSWORD),
        )
        .await
        .expect("the integration database is reachable");

    parameters_filter_rows(session.as_ref(), engine, "it_query_parameters").await;
    let positional = run_bound(
        session.as_ref(),
        engine,
        "SELECT ?, ?",
        &[("1", Cell::Int(40)), ("2", Cell::Text("x".into()))],
    )
    .await;
    assert_eq!(
        positional,
        vec![vec![Cell::Int(40), Cell::Text("x".into())]]
    );
}

#[tokio::test]
#[ignore = "integration suite"]
async fn sqlite_binds_named_and_question_mark_parameters() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("parameters.sqlite");
    std::fs::write(&path, b"").unwrap();
    let session = SqliteConnector::new()
        .connect(
            &config(EngineKind::Sqlite, 0, path.to_string_lossy().into_owned()),
            None,
        )
        .await
        .unwrap();

    parameters_filter_rows(session.as_ref(), EngineKind::Sqlite, "it_query_parameters").await;
    let positional = run_bound(
        session.as_ref(),
        EngineKind::Sqlite,
        "SELECT ?, ?",
        &[("1", Cell::Int(40)), ("2", Cell::Text("x".into()))],
    )
    .await;
    assert_eq!(
        positional,
        vec![vec![Cell::Int(40), Cell::Text("x".into())]]
    );
}
