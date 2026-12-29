//! Parameters and grid edits against the compose PostgreSQL: values bind as text and the server parses them
//! as each placeholder's type, and the statements `edits` builds run and change the right rows. Run with:
//!
//! `cargo test --all-features --test postgres_params -- --ignored`

#![cfg(feature = "contract-tests")]

use oxbow_lib::domain::{Cell, ConnectionConfig, DriverError, EngineKind, TlsMode};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::edits::{PendingChange, TableRef, build_statements};

const PASSWORD: &str = "oxbow";

async fn connect() -> Box<dyn Session> {
    let config = ConnectionConfig {
        id: "it-postgres-params".into(),
        name: "Integration PostgreSQL params".into(),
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
    PostgresConnector::new()
        .connect(&config, Some(PASSWORD))
        .await
        .expect("the integration database is reachable")
}

async fn rows(session: &dyn Session, sql: &str, params: &[Cell]) -> Vec<Vec<Cell>> {
    let sink = RecordingSink::default();
    session
        .execute(sql, params, &sink)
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

fn text(value: &str) -> Cell {
    Cell::Text(value.into())
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn every_cell_binds_to_its_column_type() {
    let session = connect().await;
    let params = [
        Cell::Int(9_007_199_254_740_993),
        Cell::Decimal("12345678901234567890.123".into()),
        Cell::Float(f64::NAN),
        Cell::Bool(true),
        Cell::TimestampTz("2026-10-21T04:56:09+00:00".into()),
        Cell::Date("2026-10-21".into()),
        Cell::Json(r#"{"a": 1}"#.into()),
        Cell::Bytes(vec![0x00, 0xff]),
        Cell::Uuid("123e4567-e89b-12d3-a456-426614174000".into()),
        Cell::Array(vec![Cell::Int(1), Cell::Null, Cell::Int(3)]),
        Cell::Array(vec![text(r#"a "b", {c}"#), text("")]),
        Cell::Null,
    ];

    let result = rows(
        session.as_ref(),
        "select $1::int8, $2::numeric, $3::float8, $4::bool, $5::timestamptz, $6::date, $7::jsonb, \
         $8::bytea, $9::uuid, $10::int4[], $11::text[], $12::text",
        &params,
    )
    .await;

    let [row] = result.as_slice() else {
        panic!("expected one row, got {result:?}");
    };
    assert_eq!(row[0], Cell::Int(9_007_199_254_740_993));
    assert_eq!(row[1], Cell::Decimal("12345678901234567890.123".into()));
    assert!(matches!(row[2], Cell::Float(value) if value.is_nan()));
    assert_eq!(row[3..], params[3..]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_value_the_column_type_rejects_is_a_query_error() {
    let session = connect().await;

    let result = session
        .execute(
            "select $1::date",
            &[text("not a date")],
            &RecordingSink::default(),
        )
        .await;

    assert!(
        matches!(&result, Err(DriverError::Query { code: Some(code), .. }) if code == "22007"),
        "unexpected result: {result:?}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn grid_edits_change_exactly_the_edited_rows() {
    let session = connect().await;
    let session = session.as_ref();
    rows(
        session,
        "create temporary table it_edits (id int8 primary key, name text, born date, price numeric)",
        &[],
    )
    .await;
    let table = TableRef {
        schema: None,
        table: "it_edits".into(),
    };
    // Ids above 2^53 are the ones JavaScript would round, so they prove the key round-trips exactly.
    let big = 9_007_199_254_740_993;
    let insert = |id: i64, name: &str| PendingChange::Insert {
        values: vec![
            ("id".into(), Cell::Int(id)),
            ("name".into(), text(name)),
            ("born".into(), Cell::Date("2000-01-01".into())),
            ("price".into(), Cell::Decimal("1.10".into())),
        ],
    };
    let changes = [
        insert(big, "first"),
        insert(big + 1, "second"),
        insert(big + 2, "third"),
        PendingChange::Update {
            key: vec![("id".into(), Cell::Int(big))],
            set: vec![
                ("name".into(), text("it's edited")),
                ("born".into(), Cell::Null),
                (
                    "price".into(),
                    Cell::Decimal("99999999999999999999.99".into()),
                ),
            ],
            defaults: Vec::new(),
        },
        PendingChange::Delete {
            key: vec![("id".into(), Cell::Int(big + 1))],
        },
    ];

    for statement in build_statements(EngineKind::Postgres, &table, &changes).expect("statements") {
        session
            .execute(&statement.sql, &statement.params, &RecordingSink::default())
            .await
            .unwrap_or_else(|error| panic!("{} failed: {error}", statement.sql));
    }

    assert_eq!(
        rows(
            session,
            "select id, name, born, price from it_edits order by id",
            &[]
        )
        .await,
        [
            vec![
                Cell::Int(big),
                text("it's edited"),
                Cell::Null,
                Cell::Decimal("99999999999999999999.99".into()),
            ],
            vec![
                Cell::Int(big + 2),
                text("third"),
                Cell::Date("2000-01-01".into()),
                Cell::Decimal("1.10".into()),
            ],
        ]
    );
}
