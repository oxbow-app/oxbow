//! The driver contract, types, statements, cancel and schema against a real MySQL on `localhost:33069` (user,
//! password and database `oxbow`). Every test is `#[ignore]`d so a plain `cargo test` reports them as ignored;
//! with the server running, run them with:
//!
//! `cargo test --all-features --test mysql_contract -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

use std::time::Duration;

use oxbow_lib::domain::{Cell, ColumnMeta, ConnectionConfig, DriverError, TableKind, TlsMode};
use oxbow_lib::drivers::contract::{self, RecordingSink, SinkEvent};
use oxbow_lib::drivers::{Connector, Session};

const PASSWORD: &str = "oxbow";

/// Ten rows, 0 to 9; cross joins of it stream rows without materializing them.
const DIGITS: &str = "WITH d(n) AS (SELECT 0 UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4 \
     UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9)";

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-mysql".into(),
        name: "Integration MySQL".into(),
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

async fn run(session: &dyn Session, sql: &str) -> Vec<Vec<Cell>> {
    let sink = RecordingSink::default();
    session
        .execute(sql, &[], &sink)
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
    rows(&sink)
}

fn rows(sink: &RecordingSink) -> Vec<Vec<Cell>> {
    sink.events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect()
}

fn columns(sink: &RecordingSink) -> Vec<ColumnMeta> {
    sink.events()
        .into_iter()
        .find_map(|event| match event {
            SinkEvent::Columns(columns) => Some(columns),
            SinkEvent::Rows(_) => None,
        })
        .expect("columns were sent")
}

fn text(value: &str) -> Cell {
    Cell::Text(value.into())
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn mysql_satisfies_the_driver_contract() {
    let session = connect().await;

    // More rows than one batch, so batching is exercised too.
    contract::assert_session_contract(
        session.as_ref(),
        &format!("{DIGITS} SELECT a.n FROM d a, d b, d c, d e LIMIT 1234"),
        1234,
        // 10^9 rows, far more than the test reads before cancelling.
        &format!("{DIGITS} SELECT a.n FROM d a, d b, d c, d e, d f, d g, d h, d i, d j"),
    )
    .await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_session_knows_which_server_it_is_connected_to() {
    let session = connect().await;

    assert_eq!(session.detected_engine(), Some(mysql_target::engine()));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_wrong_password_is_an_authentication_failure() {
    let result = mysql_target::connector()
        .connect(&config(), Some("not-the-password"))
        .await;

    assert!(
        matches!(&result, Err(DriverError::AuthenticationFailed { message }) if !message.contains("not-the-password")),
        "unexpected result: {:?}",
        result.err()
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_database_the_user_may_not_use_is_access_denied() {
    let mut config = config();
    config.database = Some("mysql".into());

    let result = mysql_target::connector()
        .connect(&config, Some(PASSWORD))
        .await;

    assert!(
        matches!(&result, Err(DriverError::AccessDenied { .. })),
        "unexpected result: {:?}",
        result.err()
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_plain_connection_announces_itself_as_oxbow() {
    // Over TLS the server never sees the attributes: mysql_async sends the capability for them only in the
    // handshake response after the TLS switch, but the server keeps the capabilities of the TLS request.
    let mut config = config();
    config.tls = TlsMode::Disable;
    let session = mysql_target::connector()
        .connect(&config, Some(PASSWORD))
        .await
        .expect("the integration database is reachable");
    // MariaDB ships with `performance_schema` off, and then records no connection attributes: there is
    // nothing to read the name back from, although the client sent it.
    if run(session.as_ref(), "SELECT @@performance_schema").await == [vec![Cell::Int(0)]] {
        assert!(
            mysql_target::is_mariadb(),
            "MySQL has performance_schema on"
        );
        return;
    }

    let result = run(
        session.as_ref(),
        "SELECT ATTR_VALUE FROM performance_schema.session_account_connect_attrs \
         WHERE PROCESSLIST_ID = CONNECTION_ID() AND ATTR_NAME = 'program_name'",
    )
    .await;

    assert_eq!(result, [vec![text("Oxbow")]]);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn table_columns_map_to_their_cells() {
    let session = connect().await;
    let session = session.as_ref();
    run(session, "DROP TABLE IF EXISTS it_types").await;
    run(
        session,
        "CREATE TABLE it_types (
           i TINYINT, flag TINYINT(1), big BIGINT, ubig BIGINT UNSIGNED, y YEAR, b BIT(10),
           dec_col DECIMAL(30,4), f FLOAT, dbl DOUBLE,
           d DATE, t TIME(3), dt DATETIME(3), ts TIMESTAMP,
           j JSON, vc VARCHAR(10), bin_coll VARCHAR(10) COLLATE utf8mb4_bin, txt TEXT, ch CHAR(3),
           e ENUM('a','b'), s SET('x','y'),
           bn BINARY(2), vb VARBINARY(10), bl BLOB, g GEOMETRY, nothing INT
         )",
    )
    .await;
    run(
        session,
        "INSERT INTO it_types VALUES (
           -128, 1, -9223372036854775808, 18446744073709551615, 2026, b'1000000001',
           12345678901234567890.1230, 0.1, 1.5,
           '2026-10-21', '-838:59:59.000', '2026-10-21 01:56:09.500', '2026-10-21 04:56:09',
           '{\"a\": 12345678901234567890, \"b\": [1.000]}', 'añ', 'Bin', 'long text', 'ab',
           'b', 'x,y',
           X'00FF', X'DEADBEEF', X'0001', ST_GeomFromText('POINT(1 2)'), NULL
         )",
    )
    .await;

    let sink = RecordingSink::default();
    session
        .execute("SELECT * FROM it_types", &[], &sink)
        .await
        .expect("the select runs");

    let [row] = rows(&sink).try_into().expect("one row");
    assert_eq!(
        row[..24],
        [
            Cell::Int(-128),
            Cell::Int(1),
            Cell::Int(i64::MIN),
            Cell::Decimal("18446744073709551615".into()),
            Cell::Int(2026),
            Cell::Int(513),
            Cell::Decimal("12345678901234567890.1230".into()),
            Cell::Float(0.1),
            Cell::Float(1.5),
            Cell::Date("2026-10-21".into()),
            Cell::Time("-838:59:59.000".into()),
            Cell::Timestamp("2026-10-21T01:56:09.500".into()),
            Cell::TimestampTz("2026-10-21T04:56:09+00:00".into()),
            // MySQL stores JSON parsed and prints it back in its own normalized form. MariaDB's JSON is a
            // LONGTEXT with a `json_valid` check: it keeps the text as written, and a result's metadata
            // cannot tell it from any other text.
            mysql_target::pick(
                Cell::Json(r#"{"a": 12345678901234567890, "b": [1.0]}"#.into()),
                text(r#"{"a": 12345678901234567890, "b": [1.000]}"#),
            ),
            text("añ"),
            text("Bin"),
            text("long text"),
            text("ab"),
            text("b"),
            text("x,y"),
            Cell::Bytes(vec![0x00, 0xff]),
            Cell::Bytes(vec![0xde, 0xad, 0xbe, 0xef]),
            Cell::Bytes(vec![0x00, 0x01]),
            Cell::Other {
                type_name: "geometry".into(),
                text: "POINT(1 2)".into(),
            },
        ]
    );
    assert_eq!(row[24], Cell::Null);

    let type_names: Vec<String> = columns(&sink)
        .into_iter()
        .map(|column| column.type_name)
        .collect();
    assert_eq!(
        type_names,
        [
            "tinyint",
            "tinyint",
            "bigint",
            "bigint unsigned",
            "year",
            "bit",
            "decimal",
            "float",
            "double",
            "date",
            "time",
            "datetime",
            "timestamp",
            mysql_target::pick("json", "text"),
            "varchar",
            "varchar",
            "text",
            "char",
            "enum",
            "set",
            "binary",
            "varbinary",
            "blob",
            "geometry",
            "int",
        ]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn zero_dates_are_kept_as_text() {
    let session = connect().await;
    let session = session.as_ref();
    run(session, "SET SESSION sql_mode = ''").await;
    run(session, "DROP TABLE IF EXISTS it_zero_dates").await;
    run(
        session,
        "CREATE TABLE it_zero_dates (d DATE, dt DATETIME, partial DATE)",
    )
    .await;
    run(
        session,
        "INSERT INTO it_zero_dates VALUES ('0000-00-00', '0000-00-00 00:00:00', '2026-10-00')",
    )
    .await;

    assert_eq!(
        run(session, "SELECT d, dt, partial FROM it_zero_dates").await,
        [vec![
            text("0000-00-00"),
            text("0000-00-00 00:00:00"),
            text("2026-10-00")
        ]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn expressions_map_to_their_cells() {
    let session = connect().await;

    // MariaDB has no JSON type to cast to: its JSON functions return text.
    let json = mysql_target::pick("CAST('{\"k\":1}' AS JSON)", "JSON_OBJECT('k', 1)");
    let result = run(
        session.as_ref(),
        &format!(
            "SELECT 1, 'x', NULL, 1.50, CAST(0.1 AS FLOAT), X'00FF', TIME('100:00:00'), \
             CAST('2026-10-21 01:56:09.123456' AS DATETIME(6)), {json}"
        ),
    )
    .await;

    assert_eq!(
        result,
        [vec![
            Cell::Int(1),
            text("x"),
            Cell::Null,
            Cell::Decimal("1.50".into()),
            Cell::Float(0.1),
            Cell::Bytes(vec![0x00, 0xff]),
            Cell::Time("100:00:00".into()),
            Cell::Timestamp("2026-10-21T01:56:09.123456".into()),
            mysql_target::pick(Cell::Json(r#"{"k": 1}"#.into()), text(r#"{"k": 1}"#)),
        ]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn statements_without_rows_report_affected_rows() {
    let session = connect().await;
    let session = session.as_ref();
    run(
        session,
        "CREATE TEMPORARY TABLE it_affected (n INT) SELECT 1 AS n UNION ALL SELECT 2 UNION ALL SELECT 3",
    )
    .await;

    let summary = session
        .execute(
            "UPDATE it_affected SET n = n + 1",
            &[],
            &RecordingSink::default(),
        )
        .await
        .expect("the update runs");

    assert_eq!(summary.rows_affected, Some(3));
    assert_eq!(summary.rows_returned, 0);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_script_with_several_statements_is_rejected_and_runs_nothing() {
    let session = connect().await;
    let session = session.as_ref();
    run(session, "DROP TABLE IF EXISTS it_script").await;

    let result = session
        .execute(
            "CREATE TABLE it_script (n INT); SELECT 1",
            &[],
            &RecordingSink::default(),
        )
        .await;

    assert!(
        matches!(&result, Err(DriverError::Query { code: Some(code), .. }) if code == "42000"),
        "unexpected result: {result:?}"
    );
    assert_eq!(
        run(
            session,
            "SELECT COUNT(*) FROM information_schema.TABLES \
             WHERE TABLE_SCHEMA = 'oxbow' AND TABLE_NAME = 'it_script'"
        )
        .await,
        [vec![Cell::Int(0)]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn statements_mysql_cannot_prepare_still_run() {
    let session = connect().await;
    let session = session.as_ref();
    run(session, "DROP PROCEDURE IF EXISTS it_proc").await;

    // `CREATE PROCEDURE` with a body is not preparable; it goes through the text protocol.
    run(
        session,
        "CREATE PROCEDURE it_proc() BEGIN SELECT 41 + 1 AS answer; SELECT 'second'; END",
    )
    .await;
    // `CALL` returns two result sets and a final status; the first is shown, the rest is read past.
    let sink = RecordingSink::default();
    session
        .execute("CALL it_proc()", &[], &sink)
        .await
        .expect("the call runs");

    assert_eq!(rows(&sink), [vec![Cell::Int(42)]]);
    assert_eq!(run(session, "SELECT 'next'").await, [vec![text("next")]]);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_script_hidden_behind_an_unpreparable_statement_is_rejected() {
    let session = connect().await;
    let session = session.as_ref();
    run(session, "DROP PROCEDURE IF EXISTS it_sneaky").await;

    let result = session
        .execute(
            "CREATE PROCEDURE it_sneaky() SELECT 1; DROP TABLE IF EXISTS it_types",
            &[],
            &RecordingSink::default(),
        )
        .await;

    assert!(
        matches!(&result, Err(DriverError::Query { code: Some(code), .. }) if code == "42000"),
        "unexpected result: {result:?}"
    );
    assert_eq!(
        run(
            session,
            "SELECT COUNT(*) FROM information_schema.ROUTINES \
             WHERE ROUTINE_SCHEMA = 'oxbow' AND ROUTINE_NAME = 'it_sneaky'"
        )
        .await,
        [vec![Cell::Int(0)]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn load_data_local_infile_is_refused() {
    let session = connect().await;

    let result = session
        .execute(
            "LOAD DATA LOCAL INFILE '/etc/hosts' INTO TABLE it_types",
            &[],
            &RecordingSink::default(),
        )
        .await;

    assert!(
        matches!(&result, Err(DriverError::Query { message, code: None }) if message.contains("LOCAL INFILE")),
        "unexpected result: {result:?}"
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_server_error_is_a_query_error_with_its_sqlstate() {
    let session = connect().await;

    let result = session
        .execute(
            "SELECT * FROM it_does_not_exist",
            &[],
            &RecordingSink::default(),
        )
        .await;

    assert!(
        matches!(&result, Err(DriverError::Query { code: Some(code), .. }) if code == "42S02"),
        "unexpected result: {result:?}"
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn cancel_stops_a_running_statement() {
    let session = connect().await;
    let sink = RecordingSink::default();

    // `SLEEP` and `BENCHMARK` return normally when killed, so the busy statement counts 10^10 rows.
    let busy =
        format!("{DIGITS} SELECT COUNT(*) FROM d a, d b, d c, d e, d f, d g, d h, d i, d j, d k");

    let (result, cancelled) = tokio::join!(session.execute(&busy, &[], &sink), async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        session.cancel().await
    });

    cancelled.expect("the cancel request is sent");
    assert_eq!(result.err(), Some(DriverError::Cancelled));
    assert_eq!(
        run(session.as_ref(), "SELECT 1").await,
        [vec![Cell::Int(1)]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_kill_that_lands_between_statements_is_ignored() {
    // The race `cancel` documents: the statement finished before `KILL QUERY` arrived.
    let session = connect().await;
    let [row] = run(session.as_ref(), "SELECT CONNECTION_ID()")
        .await
        .try_into()
        .expect("one row");
    let [Cell::Int(id)] = row.as_slice() else {
        panic!("unexpected connection id {row:?}");
    };
    let other = connect().await;
    run(other.as_ref(), &format!("KILL QUERY {id}")).await;

    let count = format!("{DIGITS} SELECT COUNT(*) FROM d a, d b, d c, d e, d f");
    assert_eq!(
        run(session.as_ref(), &count).await,
        [vec![Cell::Int(100_000)]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_cancel_with_nothing_running_does_not_touch_the_next_statement() {
    let session = connect().await;

    session.cancel().await.expect("nothing to cancel");

    assert_eq!(
        run(
            session.as_ref(),
            "SELECT BENCHMARK(1000000, SHA2('x', 256))"
        )
        .await,
        [vec![Cell::Int(0)]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn schema_lists_databases_and_hides_system_ones() {
    let session = connect().await;
    let session = session.as_ref();
    run(session, "DROP VIEW IF EXISTS it_view").await;
    run(session, "DROP TABLE IF EXISTS it_schema").await;
    run(session, "CREATE TABLE it_schema (id INT PRIMARY KEY)").await;
    run(session, "CREATE VIEW it_view AS SELECT id FROM it_schema").await;

    let tree = session.schema().await.expect("the schema loads");

    let names: Vec<&str> = tree
        .schemas
        .iter()
        .map(|schema| schema.name.as_str())
        .collect();
    assert!(names.contains(&"oxbow"), "{names:?}");
    for hidden in ["mysql", "sys", "performance_schema", "information_schema"] {
        assert!(!names.contains(&hidden), "{hidden} is shown");
    }
    let oxbow = tree
        .schemas
        .iter()
        .find(|schema| schema.name == "oxbow")
        .expect("oxbow is listed");
    let kind_of = |name: &str| {
        oxbow
            .tables
            .iter()
            .find(|table| table.name == name)
            .map(|table| table.kind)
    };
    assert_eq!(kind_of("it_schema"), Some(TableKind::Table));
    assert_eq!(kind_of("it_view"), Some(TableKind::View));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn columns_report_type_nullability_and_primary_key_in_order() {
    let session = connect().await;
    let session = session.as_ref();
    run(session, "DROP TABLE IF EXISTS it_columns").await;
    run(
        session,
        "CREATE TABLE it_columns (
           tenant INT NOT NULL, note VARCHAR(20), id BIGINT UNSIGNED NOT NULL, code CHAR(2) NOT NULL,
           PRIMARY KEY (tenant, id), UNIQUE KEY (code)
         )",
    )
    .await;

    let mut columns = session
        .columns("oxbow", "it_columns")
        .await
        .expect("the columns load");
    for column in &mut columns {
        column.type_name = mysql_target::declared(&column.type_name);
    }

    let column = |name: &str, type_name: &str, nullable: bool, is_primary_key: bool| ColumnMeta {
        name: name.into(),
        type_name: type_name.into(),
        nullable: Some(nullable),
        is_primary_key,
        source: None,
    };
    assert_eq!(
        columns,
        [
            column("tenant", "int", false, true),
            column("note", "varchar(20)", true, false),
            column("id", "bigint unsigned", false, true),
            column("code", "char(2)", false, false),
        ]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn columns_of_a_missing_table_is_a_query_error() {
    let session = connect().await;

    let result = session.columns("oxbow", "it_nope").await;

    assert!(
        matches!(&result, Err(DriverError::Query { code: Some(code), .. }) if code == "42S02"),
        "unexpected result: {result:?}"
    );
}
