//! Parameters and grid edits against the compose MySQL: each `Cell` binds the way MySQL handles it (see
//! `drivers/mysql/params.rs`), and the statements `edits` builds run and change the right rows. Run with:
//!
//! `cargo test --all-features --test mysql_params -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

use oxbow_lib::domain::{Cell, ConnectionConfig, DriverError, EngineKind, TlsMode};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::edits::{PendingChange, TableRef, build_statements};

const PASSWORD: &str = "oxbow";
/// 2^53 + 1: the first integer JavaScript cannot represent, and that a double comparison confuses with 2^53.
const BIG: i64 = 9_007_199_254_740_993;

async fn connect() -> Box<dyn Session> {
    let config = ConnectionConfig {
        id: "it-mysql-params".into(),
        name: "Integration MySQL params".into(),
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
    };
    mysql_target::connector()
        .connect(&config, Some(PASSWORD))
        .await
        .expect("the integration database is reachable")
}

async fn rows(session: &dyn Session, sql: &str, params: &[Cell]) -> Vec<Vec<Cell>> {
    let sink = RecordingSink::default();
    session
        .execute(sql, params, &sink)
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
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

/// The temporary tables live on the session's connection, so every test gets its own.
async fn table(session: &dyn Session, name: &str, columns: &str) {
    rows(
        session,
        &format!("CREATE TEMPORARY TABLE {name} ({columns})"),
        &[],
    )
    .await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn every_cell_binds_to_its_column_type_and_reads_back_the_same() {
    let session = connect().await;
    let session = session.as_ref();
    table(
        session,
        "it_bind",
        "big BIGINT, ubig BIGINT UNSIGNED, price DECIMAL(30,3), ratio DOUBLE, flag TINYINT(1), \
         born DATE, at DATETIME(3), shifted DATETIME, span TIME, doc JSON, name VARCHAR(20), \
         raw VARBINARY(10), blob_col BLOB, bits BIT(8), choice ENUM('a','b'), nothing INT",
    )
    .await;
    let params = [
        Cell::Int(BIG),
        Cell::Decimal("18446744073709551615".into()),
        Cell::Decimal("12345678901234567890.123".into()),
        Cell::Float(0.1),
        Cell::Bool(true),
        Cell::Date("2026-10-21".into()),
        Cell::Timestamp("2026-10-21T01:56:09.500".into()),
        // MySQL converts the offset to the session time zone (UTC in the container).
        Cell::TimestampTz("2026-10-21T01:56:09-03:00".into()),
        Cell::Time("-838:59:59".into()),
        Cell::Json(r#"{"a": 1}"#.into()),
        text("it's ñ"),
        // Bytes that are not UTF-8 must arrive untouched.
        Cell::Bytes(vec![0x00, 0xff, 0x80, 0x27]),
        Cell::Bytes(vec![0xde, 0xad, 0xbe, 0xef]),
        Cell::Int(0b1010_0101),
        text("b"),
        Cell::Null,
    ];

    rows(
        session,
        "INSERT INTO it_bind VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        &params,
    )
    .await;

    assert_eq!(
        rows(session, "SELECT * FROM it_bind", &[]).await,
        [vec![
            Cell::Int(BIG),
            Cell::Decimal("18446744073709551615".into()),
            Cell::Decimal("12345678901234567890.123".into()),
            Cell::Float(0.1),
            Cell::Int(1),
            Cell::Date("2026-10-21".into()),
            Cell::Timestamp("2026-10-21T01:56:09.500".into()),
            Cell::Timestamp("2026-10-21T04:56:09".into()),
            Cell::Time("-838:59:59".into()),
            // MariaDB's JSON is a LONGTEXT with a `json_valid` check; results cannot tell it from text.
            mysql_target::pick(Cell::Json(r#"{"a": 1}"#.into()), text(r#"{"a": 1}"#)),
            text("it's ñ"),
            Cell::Bytes(vec![0x00, 0xff, 0x80, 0x27]),
            Cell::Bytes(vec![0xde, 0xad, 0xbe, 0xef]),
            Cell::Int(0b1010_0101),
            text("b"),
            Cell::Null,
        ]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn integer_keys_above_2_pow_53_match_exactly_one_row() {
    let session = connect().await;
    let session = session.as_ref();
    table(session, "it_big_keys", "id BIGINT PRIMARY KEY").await;
    for id in [BIG - 1, BIG, BIG + 1] {
        rows(
            session,
            "INSERT INTO it_big_keys VALUES (?)",
            &[Cell::Int(id)],
        )
        .await;
    }

    assert_eq!(
        rows(
            session,
            "SELECT id FROM it_big_keys WHERE id = ?",
            &[Cell::Int(BIG)]
        )
        .await,
        [vec![Cell::Int(BIG)]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn unsigned_keys_above_i64_max_match_exactly_one_row() {
    let session = connect().await;
    let session = session.as_ref();
    table(
        session,
        "it_unsigned_keys",
        "id BIGINT UNSIGNED PRIMARY KEY",
    )
    .await;
    for id in ["18446744073709551614", "18446744073709551615"] {
        rows(
            session,
            "INSERT INTO it_unsigned_keys VALUES (?)",
            &[Cell::Decimal(id.into())],
        )
        .await;
    }

    assert_eq!(
        rows(
            session,
            "SELECT id FROM it_unsigned_keys WHERE id = ?",
            &[Cell::Decimal("18446744073709551614".into())]
        )
        .await,
        [vec![Cell::Decimal("18446744073709551614".into())]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn decimal_keys_with_a_fraction_match_exactly_one_row() {
    let session = connect().await;
    let session = session.as_ref();
    table(
        session,
        "it_decimal_keys",
        "price DECIMAL(30,2) PRIMARY KEY",
    )
    .await;
    for price in ["99999999999999999999.98", "99999999999999999999.99"] {
        rows(
            session,
            "INSERT INTO it_decimal_keys VALUES (?)",
            &[Cell::Decimal(price.into())],
        )
        .await;
    }

    assert_eq!(
        rows(
            session,
            "SELECT price FROM it_decimal_keys WHERE price = ?",
            &[Cell::Decimal("99999999999999999999.98".into())]
        )
        .await,
        [vec![Cell::Decimal("99999999999999999999.98".into())]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn binary_keys_match_their_raw_bytes() {
    let session = connect().await;
    let session = session.as_ref();
    table(session, "it_binary_keys", "id VARBINARY(4) PRIMARY KEY").await;
    for id in [vec![0xff, 0x00], vec![0xff, 0x01]] {
        rows(
            session,
            "INSERT INTO it_binary_keys VALUES (?)",
            &[Cell::Bytes(id)],
        )
        .await;
    }

    assert_eq!(
        rows(
            session,
            "SELECT id FROM it_binary_keys WHERE id = ?",
            &[Cell::Bytes(vec![0xff, 0x01])]
        )
        .await,
        [vec![Cell::Bytes(vec![0xff, 0x01])]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_value_the_column_type_rejects_is_a_query_error() {
    let session = connect().await;
    let session = session.as_ref();
    table(session, "it_reject", "born DATE").await;

    let result = session
        .execute(
            "INSERT INTO it_reject VALUES (?)",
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
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_float_mysql_cannot_store_is_refused_before_sending() {
    let session = connect().await;

    let result = session
        .execute(
            "SELECT ?",
            &[Cell::Float(f64::INFINITY)],
            &RecordingSink::default(),
        )
        .await;

    assert!(
        matches!(&result, Err(DriverError::Query { code: None, .. })),
        "unexpected result: {result:?}"
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_wrong_number_of_parameters_is_a_query_error() {
    let session = connect().await;

    let result = session
        .execute("SELECT ?, ?", &[Cell::Int(1)], &RecordingSink::default())
        .await;

    assert!(
        matches!(&result, Err(DriverError::Query { .. })),
        "unexpected result: {result:?}"
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn grid_edits_change_exactly_the_edited_rows() {
    let session = connect().await;
    let session = session.as_ref();
    table(
        session,
        "it_edits",
        "id BIGINT PRIMARY KEY, name VARCHAR(40), born DATE, price DECIMAL(22,2), seen DATETIME(3), \
         data VARBINARY(8)",
    )
    .await;
    let table = TableRef {
        schema: Some("oxbow".into()),
        table: "it_edits".into(),
    };
    let insert = |id: i64, name: &str| PendingChange::Insert {
        values: vec![
            ("id".into(), Cell::Int(id)),
            ("name".into(), text(name)),
            ("born".into(), Cell::Date("2000-01-01".into())),
            ("price".into(), Cell::Decimal("1.10".into())),
            (
                "seen".into(),
                Cell::Timestamp("2026-10-21T01:56:09.500".into()),
            ),
            ("data".into(), Cell::Bytes(vec![0x00, 0xff])),
        ],
    };
    // Ids around 2^53 are the ones JavaScript and double comparisons confuse, so they prove the key
    // round-trips exactly.
    let changes = [
        insert(BIG, "first"),
        insert(BIG + 1, "second"),
        insert(BIG + 2, "third"),
        PendingChange::Update {
            key: vec![("id".into(), Cell::Int(BIG))],
            set: vec![
                ("name".into(), text("it's `edited`")),
                ("born".into(), Cell::Null),
                (
                    "price".into(),
                    Cell::Decimal("99999999999999999999.99".into()),
                ),
                ("data".into(), Cell::Bytes(vec![0x80, 0x27, 0x5c])),
            ],
            defaults: Vec::new(),
        },
        PendingChange::Delete {
            key: vec![("id".into(), Cell::Int(BIG + 1))],
        },
    ];

    for statement in build_statements(EngineKind::MySql, &table, &changes).expect("statements") {
        session
            .execute(&statement.sql, &statement.params, &RecordingSink::default())
            .await
            .unwrap_or_else(|error| panic!("{} failed: {error}", statement.sql));
    }

    assert_eq!(
        rows(
            session,
            "SELECT id, name, born, price, seen, data FROM it_edits ORDER BY id",
            &[]
        )
        .await,
        [
            vec![
                Cell::Int(BIG),
                text("it's `edited`"),
                Cell::Null,
                Cell::Decimal("99999999999999999999.99".into()),
                Cell::Timestamp("2026-10-21T01:56:09.500".into()),
                Cell::Bytes(vec![0x80, 0x27, 0x5c]),
            ],
            vec![
                Cell::Int(BIG + 2),
                text("third"),
                Cell::Date("2000-01-01".into()),
                Cell::Decimal("1.10".into()),
                Cell::Timestamp("2026-10-21T01:56:09.500".into()),
                Cell::Bytes(vec![0x00, 0xff]),
            ],
        ]
    );
}
