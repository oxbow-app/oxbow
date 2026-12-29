//! `edits::apply_edits` against the compose PostgreSQL: edits commit together, and a failing change or
//! a key that matches no row rolls everything back and leaves the session usable. Run with:
//!
//! `cargo test --all-features --test postgres_apply_edits -- --ignored`

#![cfg(feature = "contract-tests")]

use oxbow_lib::domain::{Cell, ColumnMeta, ConnectionConfig, EngineKind, TlsMode};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent, SourcesSink};
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::edits::{ApplyEditsError, apply_edits};
use oxbow_lib::edits::{PendingChange, TableRef};
use oxbow_lib::sessions::edit_target;

async fn connect_with_table() -> Box<dyn Session> {
    let config = ConnectionConfig {
        id: "it-postgres-apply-edits".into(),
        name: "Integration PostgreSQL apply edits".into(),
        engine: EngineKind::Postgres,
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
    let session = PostgresConnector::new()
        .connect(&config, Some("oxbow"))
        .await
        .expect("the integration database is reachable");
    session
        .execute(
            "create temporary table it_apply (id int8 primary key, name text)",
            &[],
            &RecordingSink::default(),
        )
        .await
        .expect("the temp table is created");
    session
}

fn table() -> TableRef {
    TableRef {
        schema: None,
        table: "it_apply".into(),
    }
}

fn insert(id: i64, name: &str) -> PendingChange {
    PendingChange::Insert {
        values: vec![
            ("id".into(), Cell::Int(id)),
            ("name".into(), Cell::Text(name.into())),
        ],
    }
}

fn rename(id: i64, name: &str) -> PendingChange {
    PendingChange::Update {
        key: vec![("id".into(), Cell::Int(id))],
        set: vec![("name".into(), Cell::Text(name.into()))],
        defaults: Vec::new(),
    }
}

async fn names(session: &dyn Session) -> Vec<Vec<Cell>> {
    let sink = RecordingSink::default();
    session
        .execute("select id, name from it_apply order by id", &[], &sink)
        .await
        .expect("the table is readable");
    sink.events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect()
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn edits_commit_together() {
    let session = connect_with_table().await;

    let total = apply_edits(
        session.as_ref(),
        EngineKind::Postgres,
        &table(),
        &[insert(1, "a"), insert(2, "b"), rename(1, "renamed")],
    )
    .await
    .expect("the edits apply");

    assert_eq!(total, 3);
    assert_eq!(
        names(session.as_ref()).await,
        vec![
            vec![Cell::Int(1), Cell::Text("renamed".into())],
            vec![Cell::Int(2), Cell::Text("b".into())],
        ]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_key_that_matches_no_row_rolls_back_earlier_changes() {
    let session = connect_with_table().await;

    let result = apply_edits(
        session.as_ref(),
        EngineKind::Postgres,
        &table(),
        &[insert(1, "a"), rename(404, "ghost")],
    )
    .await;

    assert!(matches!(
        result,
        Err(ApplyEditsError::RowCountMismatch {
            index: 1,
            rows_affected: Some(0)
        })
    ));
    assert!(names(session.as_ref()).await.is_empty());
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_rejected_change_rolls_back_and_leaves_the_session_usable() {
    let session = connect_with_table().await;

    let result = apply_edits(
        session.as_ref(),
        EngineKind::Postgres,
        &table(),
        &[insert(1, "a"), insert(1, "duplicate")],
    )
    .await;

    assert!(matches!(
        result,
        Err(ApplyEditsError::ChangeFailed { index: 1, .. })
    ));
    // After the rollback the session is out of the aborted transaction and runs statements again.
    assert!(names(session.as_ref()).await.is_empty());
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn an_insert_without_values_adds_a_row_of_defaults() {
    let session = connect_with_table().await;
    let sink = RecordingSink::default();
    session
        .execute(
            "create temporary table it_defaults (id serial primary key, note text default 'new')",
            &[],
            &sink,
        )
        .await
        .expect("the temp table is created");
    let defaults = TableRef {
        schema: None,
        table: "it_defaults".into(),
    };

    let written = apply_edits(
        session.as_ref(),
        EngineKind::Postgres,
        &defaults,
        &[PendingChange::Insert { values: vec![] }],
    )
    .await;

    assert_eq!(written.unwrap(), 1);
    let rows = RecordingSink::default();
    session
        .execute("select id, note from it_defaults", &[], &rows)
        .await
        .expect("the row is read back");
    let read: Vec<Vec<Cell>> = rows
        .events()
        .into_iter()
        .filter_map(|event| match event {
            SinkEvent::Rows(batch) => Some(batch),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(read, vec![vec![Cell::Int(1), Cell::Text("new".into())]]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn an_update_puts_a_column_back_to_its_default() {
    let session = connect_with_table().await;
    for sql in [
        "create temporary table it_back (id int primary key, note text default 'new')",
        "insert into it_back values (1, 'edited')",
    ] {
        session
            .execute(sql, &[], &RecordingSink::default())
            .await
            .expect("the fixture is set up");
    }
    let back = TableRef {
        schema: None,
        table: "it_back".into(),
    };

    let written = apply_edits(
        session.as_ref(),
        EngineKind::Postgres,
        &back,
        &[PendingChange::Update {
            key: vec![("id".into(), Cell::Int(1))],
            set: Vec::new(),
            defaults: vec!["note".into()],
        }],
    )
    .await;

    assert_eq!(written.unwrap(), 1);
    let rows = RecordingSink::default();
    session
        .execute("select note from it_back", &[], &rows)
        .await
        .expect("the row is read back");
    let read: Vec<Vec<Cell>> = rows
        .events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect();
    assert_eq!(read, vec![vec![Cell::Text("new".into())]]);
}

/// The columns of `sql` as the editor's buffer reads them, sources and keys included.
async fn editor_columns(session: &dyn Session, sql: &str) -> Vec<ColumnMeta> {
    let sink = SourcesSink::default();
    session
        .execute(sql, &[], &sink)
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
    match sink.0.events().into_iter().next() {
        Some(SinkEvent::Columns(columns)) => columns,
        _ => panic!("columns come first"),
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn an_editor_result_from_one_table_is_edited_through_its_key() {
    let session = {
        let session = connect_with_table().await;
        session
            .execute(
                "insert into it_apply values (1, 'first')",
                &[],
                &RecordingSink::default(),
            )
            .await
            .unwrap();
        session
    };
    let sql = "SELECT id, name AS label FROM it_apply";

    let target = edit_target(
        EngineKind::Postgres,
        sql,
        &editor_columns(&*session, sql).await,
    )
    .expect("one table with its key is editable");
    assert_eq!(target.table, "it_apply");
    assert_eq!(target.columns, ["id", "name"]);
    assert_eq!(target.key_columns, ["id"]);
    let table = TableRef {
        schema: Some(target.schema),
        table: target.table,
    };
    apply_edits(
        &*session,
        EngineKind::Postgres,
        &table,
        &[PendingChange::Update {
            key: vec![("id".into(), Cell::Int(1))],
            set: vec![("name".into(), Cell::Text("edited".into()))],
            defaults: Vec::new(),
        }],
    )
    .await
    .unwrap();

    let computed = "SELECT id, upper(name) AS shout FROM it_apply";
    assert_eq!(
        edit_target(
            EngineKind::Postgres,
            computed,
            &editor_columns(&*session, computed).await
        ),
        None
    );
    let sink = RecordingSink::default();
    session
        .execute("SELECT name FROM it_apply WHERE id = 1", &[], &sink)
        .await
        .unwrap();
    assert!(
        sink.events()
            .into_iter()
            .any(|event| matches!(event, SinkEvent::Rows(rows) if rows == vec![vec![Cell::Text("edited".into())]]))
    );
}
