//! `import::import_rows` against the compose PostgreSQL: a file imports in one transaction, a bad row
//! rolls everything back and is named, and a new table built from the preview's types is created with
//! the rows, or not at all. Run with:
//!
//! `cargo test --all-features --test postgres_import -- --ignored`

#![cfg(feature = "contract-tests")]

use std::io::Write;
use std::sync::atomic::AtomicBool;

use oxbow_lib::domain::{Cell, ConnectionConfig, DriverError, EngineKind, TlsMode};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::import::{
    ColumnMapping, ImportOptions, ImportTarget, NewTableColumn, open_file, preview_file,
};
use oxbow_lib::import::{ImportServiceError, ImportSummary, import_rows};
use tempfile::NamedTempFile;

const SCHEMA: &str = "import_it";

async fn connect() -> Box<dyn Session> {
    let config = ConnectionConfig {
        id: "it-postgres-import".into(),
        name: "Integration PostgreSQL import".into(),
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
    // The tests run in parallel, and two `CREATE SCHEMA IF NOT EXISTS` at once can still collide; the
    // loser finds the schema there anyway.
    let _ = session
        .execute(
            &format!("CREATE SCHEMA IF NOT EXISTS {SCHEMA}"),
            &[],
            &RecordingSink::default(),
        )
        .await;
    session
}

async fn run(session: &dyn Session, sql: &str) {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error}"));
}

async fn rows(session: &dyn Session, sql: &str) -> Vec<Vec<Cell>> {
    let sink = RecordingSink::default();
    session
        .execute(sql, &[], &sink)
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error}"));
    sink.events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect()
}

/// A people table with one column of each kind the import converts.
async fn people_table(session: &dyn Session, table: &str) {
    run(session, &format!("DROP TABLE IF EXISTS {SCHEMA}.{table}")).await;
    run(
        session,
        &format!(
            "CREATE TABLE {SCHEMA}.{table} (id integer PRIMARY KEY, name text, active boolean, \
             born date, price numeric(8,2))"
        ),
    )
    .await;
}

fn csv(contents: &str) -> NamedTempFile {
    let mut file = tempfile::Builder::new().suffix(".csv").tempfile().unwrap();
    file.write_all(contents.as_bytes()).unwrap();
    file
}

/// `count` people; the header is in another order and case than the table.
fn people_csv(count: usize, bad_row: Option<usize>) -> NamedTempFile {
    let mut contents = String::from("Name,ID,Active,Born,Price\n");
    for n in 1..=count {
        let id = if Some(n) == bad_row {
            "abc".to_owned()
        } else {
            n.to_string()
        };
        contents.push_str(&format!(
            "person {n},{id},{},2026-10-21,{n}.50\n",
            n % 2 == 0
        ));
    }
    csv(&contents)
}

fn into_people(table: &str) -> ImportTarget {
    let mapping = |source: &str, target: &str| ColumnMapping {
        source: source.into(),
        target: target.into(),
    };
    ImportTarget::ExistingTable {
        schema: SCHEMA.into(),
        table: table.into(),
        columns: vec![
            mapping("ID", "id"),
            mapping("Name", "name"),
            mapping("Active", "active"),
            mapping("Born", "born"),
            mapping("Price", "price"),
        ],
    }
}

async fn import(
    session: &dyn Session,
    file: &NamedTempFile,
    target: &ImportTarget,
) -> Result<ImportSummary, ImportServiceError> {
    let opened = open_file(file.path(), &ImportOptions::default()).expect("the file opens");
    import_rows(
        session,
        EngineKind::Postgres,
        opened.reader,
        target,
        &AtomicBool::new(false),
        &|_| {},
    )
    .await
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_csv_imports_into_an_existing_table() {
    let session = connect().await;
    people_table(session.as_ref(), "people_ok").await;

    let summary = import(
        session.as_ref(),
        &people_csv(1200, None),
        &into_people("people_ok"),
    )
    .await
    .expect("the import succeeds");

    assert_eq!(summary.rows_imported, 1200);
    assert_eq!(
        rows(
            session.as_ref(),
            &format!("SELECT count(*)::int8 FROM {SCHEMA}.people_ok")
        )
        .await,
        vec![vec![Cell::Int(1200)]]
    );
    assert_eq!(
        rows(
            session.as_ref(),
            &format!("SELECT id, name, active, born, price FROM {SCHEMA}.people_ok WHERE id = 2")
        )
        .await,
        vec![vec![
            Cell::Int(2),
            Cell::Text("person 2".into()),
            Cell::Bool(true),
            Cell::Date("2026-10-21".into()),
            Cell::Decimal("2.50".into()),
        ]]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_bad_row_is_named_and_nothing_is_kept() {
    let session = connect().await;
    people_table(session.as_ref(), "people_bad").await;

    let result = import(
        session.as_ref(),
        &people_csv(1000, Some(742)),
        &into_people("people_bad"),
    )
    .await;

    match result {
        Err(ImportServiceError::RowFailed {
            row: 742,
            source: DriverError::Query { code, .. },
        }) => assert_eq!(code.as_deref(), Some("22P02")),
        other => panic!("expected row 742 to fail, got {other:?}"),
    }
    assert_eq!(
        rows(
            session.as_ref(),
            &format!("SELECT count(*)::int8 FROM {SCHEMA}.people_bad")
        )
        .await,
        vec![vec![Cell::Int(0)]]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_duplicate_key_in_the_same_batch_is_found() {
    let session = connect().await;
    people_table(session.as_ref(), "people_dup").await;
    let file = csv(
        "ID,Name,Active,Born,Price\n1,a,true,2026-10-21,1\n2,b,false,2026-10-21,1\n1,c,true,2026-10-21,1\n",
    );

    let result = import(session.as_ref(), &file, &into_people("people_dup")).await;

    match result {
        Err(ImportServiceError::RowFailed {
            row: 3,
            source: DriverError::Query { code, .. },
        }) => assert_eq!(code.as_deref(), Some("23505")),
        other => panic!("expected row 3 to fail, got {other:?}"),
    }
}

fn new_people(table: &str, file: &NamedTempFile) -> ImportTarget {
    let preview = preview_file(file.path(), &ImportOptions::default(), EngineKind::Postgres)
        .expect("the preview reads the file");
    ImportTarget::NewTable {
        schema: SCHEMA.into(),
        table: table.into(),
        columns: preview
            .columns
            .into_iter()
            .map(|column| NewTableColumn {
                source: column.name.clone(),
                name: column.name.to_lowercase(),
                data_type: column.suggested_type,
            })
            .collect(),
        primary_key: vec!["id".into()],
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_new_table_takes_the_suggested_types() {
    let session = connect().await;
    run(
        session.as_ref(),
        &format!("DROP TABLE IF EXISTS {SCHEMA}.people_new"),
    )
    .await;
    let file = people_csv(3, None);

    let summary = import(session.as_ref(), &file, &new_people("people_new", &file))
        .await
        .expect("the import succeeds");

    assert!(summary.created_table);
    assert_eq!(
        rows(
            session.as_ref(),
            &format!(
                "SELECT column_name::text, data_type::text FROM information_schema.columns \
                 WHERE table_schema = '{SCHEMA}' AND table_name = 'people_new' ORDER BY ordinal_position"
            )
        )
        .await,
        [
            ("name", "text"),
            ("id", "integer"),
            ("active", "boolean"),
            ("born", "date"),
            ("price", "numeric"),
        ]
        .map(|(name, data_type)| vec![Cell::Text(name.into()), Cell::Text(data_type.into())])
        .to_vec()
    );
    assert_eq!(
        rows(
            session.as_ref(),
            &format!("SELECT count(*)::int8 FROM {SCHEMA}.people_new")
        )
        .await,
        vec![vec![Cell::Int(3)]]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_failed_import_leaves_no_new_table() {
    let session = connect().await;
    run(
        session.as_ref(),
        &format!("DROP TABLE IF EXISTS {SCHEMA}.people_gone"),
    )
    .await;
    let good = people_csv(3, None);
    let target = new_people("people_gone", &good);
    let bad =
        csv("Name,ID,Active,Born,Price\nAda,1,true,2026-10-21,1\nGrace,x,true,2026-10-21,1\n");

    let result = import(session.as_ref(), &bad, &target).await;

    assert!(matches!(
        result,
        Err(ImportServiceError::RowFailed { row: 2, .. })
    ));
    assert_eq!(
        rows(
            session.as_ref(),
            &format!("SELECT to_regclass('{SCHEMA}.people_gone')::text")
        )
        .await,
        vec![vec![Cell::Null]]
    );
}
