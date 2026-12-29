//! MySQL in real use, against `localhost:33069`: a fixture database (`realuse_it`, created as `root`, password
//! `oxbow` from `docker-compose.yml`) with every common MySQL type, composite keys, a table without a key,
//! reserved-word and odd identifiers, zero dates, a view, routines, a trigger and an event, exercised through
//! the services the UI uses. Run with the server up:
//!
//! `cargo test --all-features --test mysql_real_use -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

#[expect(dead_code, reason = "this file uses only the export helpers")]
mod export_support;

use oxbow_lib::domain::{
    Cell, ColumnMeta, ConnectionConfig, DriverError, EngineKind, RoutineKind, Row, SortDirection,
    SortKey, TableKind, TableView, TlsMode,
};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent, SourcesSink};
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::edits::{ApplyEditsError, apply_edits};
use oxbow_lib::edits::{EditError, PendingChange, TableRef};
use oxbow_lib::sessions::{BrowseResult, PageRequest, TableTarget, browse_table, edit_target};
use oxbow_lib::sql::split_statements;
use tokio::sync::OnceCell;

use export_support::{FORMATS, export_table_to_file, options_targeting};

const PASSWORD: &str = "oxbow";
const SCHEMA: &str = "realuse_it";

const FIXTURE_SQL: &str = r#"
DROP DATABASE IF EXISTS realuse_it;
CREATE DATABASE realuse_it DEFAULT CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci;
GRANT ALL PRIVILEGES ON realuse_it.* TO 'oxbow'@'%';
USE realuse_it;
CREATE TABLE customers (
  id int unsigned NOT NULL AUTO_INCREMENT PRIMARY KEY,
  name varchar(80) NOT NULL,
  email varchar(120) UNIQUE,
  active tinyint(1) NOT NULL DEFAULT 1,
  vip bool,
  flags bit(8),
  one_bit bit(1),
  tiny tinyint unsigned,
  small smallint,
  medium mediumint unsigned,
  big bigint,
  ubig bigint unsigned,
  price decimal(12,4),
  ratio float,
  score double,
  born date,
  last_seen datetime(6),
  created_at timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  updated_at timestamp(3) NULL DEFAULT NULL ON UPDATE CURRENT_TIMESTAMP(3),
  wake time,
  span time(3),
  since year,
  code char(4),
  bio text,
  notes longtext,
  avatar blob,
  token varbinary(16),
  fixed binary(4),
  status enum('new','active','gone') DEFAULT 'new',
  tags set('a','b','c'),
  doc json,
  location point,
  shape geometry,
  name_len int GENERATED ALWAYS AS (char_length(name)) VIRTUAL,
  email_domain varchar(120) GENERATED ALWAYS AS (substring_index(email, '@', -1)) STORED
) COMMENT 'People who buy things';
INSERT INTO customers (name, email, active, vip, flags, one_bit, tiny, small, medium, big, ubig, price, ratio,
  score, born, last_seen, created_at, wake, span, since, code, bio, notes, avatar, token, fixed, status, tags,
  doc, location, shape) VALUES
 ('Ada Lovelace', 'ada@example.com', 1, TRUE, b'10100101', b'1', 255, -32768, 16777215, -9223372036854775808,
  18446744073709551615, 12345678.1234, 1.5, 3.141592653589793, '1815-12-10', '2026-10-21 01:56:09.123456',
  '2026-10-21 04:56:09', '-838:59:59', '123:45:06.789', 2026, 'AB', 'Bio with ñandú 🦀 and ''quotes''',
  REPEAT('long ', 1000), X'00FF10', X'DEADBEEF', X'01020304', 'active', 'a,c',
  '{"k": [1, 2.50, "x"], "big": 12345678901234567890}', ST_GeomFromText('POINT(1 2)'),
  ST_GeomFromText('POLYGON((0 0,1 0,1 1,0 0))')),
 ('Grace 🦀 Hopper', 'grace@navy.mil', 0, FALSE, b'0', b'0', 0, 32767, 0, 9223372036854775807, 9223372036854775808,
  -0.0001, -2.25, 1e300, '2000-02-29', '1970-01-01 00:00:00.000001', '1970-01-01 00:00:01', '00:00:00', '25:00:00',
  1901, 'ZZZZ', '', '', X'', X'', X'00000000', 'gone', '', '[]', ST_GeomFromText('POINT(-70.5 -33.4)'), NULL),
 ('Nulls', NULL, 1, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL,
  '2038-01-19 03:14:07', NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL);
CREATE TABLE orders (
  customer_id int unsigned NOT NULL,
  order_no int NOT NULL,
  placed_on date NOT NULL,
  total decimal(10,2) NOT NULL DEFAULT 0,
  PRIMARY KEY (customer_id, order_no),
  CONSTRAINT orders_customer_fk FOREIGN KEY (customer_id) REFERENCES customers (id) ON DELETE CASCADE
);
INSERT INTO orders VALUES (1, 1, '2026-01-01', 10.50), (1, 2, '2026-01-02', 20), (2, 1, '2026-02-01', 0);
CREATE TABLE event_log (
  happened_at datetime NOT NULL,
  message varchar(200)
);
INSERT INTO event_log VALUES ('2026-01-01 00:00:00', 'first'), ('2026-01-01 00:00:00', 'first');
CREATE TABLE `order` (
  `select` int NOT NULL PRIMARY KEY,
  `first name` varchar(40),
  `we``ird` varchar(40),
  `from` date
);
INSERT INTO `order` VALUES (1, 'with space', 'with backtick', '2026-10-21');
SET SESSION sql_mode = '';
CREATE TABLE legacy_dates (
  id int NOT NULL PRIMARY KEY,
  d date,
  dt datetime,
  ts timestamp NULL
);
INSERT INTO legacy_dates VALUES (1, '0000-00-00', '0000-00-00 00:00:00', '0000-00-00 00:00:00'),
  (2, '2026-00-15', '2026-10-00 10:00:00', NULL), (3, '2026-10-21', '2026-10-21 10:00:00', '2026-10-21 10:00:00');
SET SESSION sql_mode = DEFAULT;
CREATE VIEW active_customers AS SELECT id, name, email FROM customers WHERE active;
DELIMITER ;;
CREATE FUNCTION order_count(customer int unsigned) RETURNS int READS SQL DATA
BEGIN
  DECLARE total int;
  SELECT count(*) INTO total FROM orders WHERE customer_id = customer;
  RETURN total;
END;;
CREATE PROCEDURE touch_customer(IN customer int unsigned)
BEGIN
  UPDATE customers SET last_seen = NOW(6) WHERE id = customer;
  SELECT id, last_seen FROM customers WHERE id = customer;
END;;
CREATE TRIGGER orders_total_check BEFORE INSERT ON orders FOR EACH ROW
BEGIN
  IF NEW.total < 0 THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'negative total';
  END IF;
END;;
DELIMITER ;
CREATE EVENT purge_log ON SCHEDULE EVERY 1 DAY DISABLE DO DELETE FROM event_log WHERE happened_at < NOW() - INTERVAL 1 YEAR;
-- A body written without DELIMITER, as people type it in a GUI client.
CREATE PROCEDURE two_results()
BEGIN
  SELECT 1 AS first;
  IF 1 THEN SELECT 2 AS second; END IF;
END;
CREATE EVENT nightly ON SCHEDULE EVERY 1 DAY DISABLE DO BEGIN
  DELETE FROM event_log WHERE message IS NULL;
  DELETE FROM event_log WHERE happened_at IS NULL;
END;
"#;

fn config(user: &str) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-real-use".into(),
        name: "Integration real use".into(),
        engine: mysql_target::engine(),
        host: "localhost".into(),
        port: mysql_target::port(),
        user: user.into(),
        database: Some(if user == "root" { "oxbow" } else { SCHEMA }.into()),
        tls: TlsMode::Prefer,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    }
}

async fn connect_as(user: &str) -> Box<dyn Session> {
    mysql_target::connector()
        .connect(&config(user), Some(PASSWORD))
        .await
        .expect("the integration database is reachable")
}

async fn run_script(session: &dyn Session, script: &str) {
    for span in split_statements(EngineKind::MySql, script) {
        let sql = span.text(script);
        session
            .execute(sql, &[], &RecordingSink::default())
            .await
            .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
    }
}

/// Creates the fixture database once for every test in this file and connects to it as `oxbow`.
async fn fixture() -> Box<dyn Session> {
    static CREATED: OnceCell<()> = OnceCell::const_new();
    CREATED
        .get_or_init(|| async {
            run_script(connect_as("root").await.as_ref(), FIXTURE_SQL).await;
        })
        .await;
    connect_as("oxbow").await
}

/// The columns and rows `sql` returns.
async fn query(session: &dyn Session, sql: &str) -> (Vec<ColumnMeta>, Vec<Row>) {
    let sink = RecordingSink::default();
    session
        .execute(sql, &[], &sink)
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
    split_events(&sink)
}

fn split_events(sink: &RecordingSink) -> (Vec<ColumnMeta>, Vec<Row>) {
    let mut columns = Vec::new();
    let mut rows = Vec::new();
    for event in sink.events() {
        match event {
            SinkEvent::Columns(found) => columns = found,
            SinkEvent::Rows(found) => rows.extend(found),
        }
    }
    (columns, rows)
}

fn rows_of(sink: &RecordingSink) -> Vec<Row> {
    split_events(sink).1
}

fn view(sort: &[(&str, SortDirection)], filter: Option<&str>) -> TableView {
    TableView {
        sort: sort
            .iter()
            .map(|(column, direction)| SortKey {
                column: (*column).into(),
                direction: *direction,
            })
            .collect(),
        filter: filter.map(Into::into),
    }
}

async fn browse(
    session: &dyn Session,
    table: &str,
    view: &TableView,
    offset: u64,
    page_size: u64,
) -> (BrowseResult, Vec<Row>) {
    let sink = RecordingSink::default();
    let result = browse_table(
        session,
        EngineKind::MySql,
        TableTarget {
            schema: SCHEMA,
            table,
            view,
        },
        PageRequest {
            offset,
            page_size: Some(page_size),
            cursor: None,
        },
        &sink,
    )
    .await
    .unwrap_or_else(|error| panic!("browsing {table} failed: {error:?}"));
    (result, rows_of(&sink))
}

fn table_ref(table: &str) -> TableRef {
    TableRef {
        schema: Some(SCHEMA.into()),
        table: table.into(),
    }
}

fn pairs(items: &[(&str, Cell)]) -> Vec<(String, Cell)> {
    items
        .iter()
        .map(|(column, cell)| ((*column).to_owned(), cell.clone()))
        .collect()
}

async fn edit(
    session: &dyn Session,
    table: &str,
    changes: &[PendingChange],
) -> Result<u64, ApplyEditsError> {
    apply_edits(session, EngineKind::MySql, &table_ref(table), changes).await
}

/// A fresh table for one edit test, so tests that change rows do not see each other.
async fn scratch_table(session: &dyn Session, name: &str, definition: &str, rows: &str) {
    run_script(
        session,
        &format!("DROP TABLE IF EXISTS {name}; CREATE TABLE {name} ({definition}); INSERT INTO {name} VALUES {rows};"),
    )
    .await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn every_common_type_decodes_to_its_cell() {
    let session = fixture().await;

    let (columns, rows) = query(session.as_ref(), "SELECT * FROM customers ORDER BY id").await;

    let value = |row: usize, column: &str| {
        let index = columns
            .iter()
            .position(|meta| meta.name == column)
            .unwrap_or_else(|| panic!("no column {column}"));
        rows[row][index].clone()
    };
    let text = |value: &str| Cell::Text(value.into());
    let expected = [
        ("id", Cell::Int(1)),
        ("name", text("Ada Lovelace")),
        ("active", Cell::Int(1)),
        ("vip", Cell::Int(1)),
        ("flags", Cell::Int(0b1010_0101)),
        ("one_bit", Cell::Int(1)),
        ("tiny", Cell::Int(255)),
        ("medium", Cell::Int(16_777_215)),
        ("big", Cell::Int(i64::MIN)),
        ("ubig", Cell::Decimal("18446744073709551615".into())),
        ("price", Cell::Decimal("12345678.1234".into())),
        ("ratio", Cell::Float(1.5)),
        ("score", Cell::Float(std::f64::consts::PI)),
        ("born", Cell::Date("1815-12-10".into())),
        (
            "last_seen",
            Cell::Timestamp("2026-10-21T01:56:09.123456".into()),
        ),
        (
            "created_at",
            Cell::TimestampTz("2026-10-21T04:56:09+00:00".into()),
        ),
        ("updated_at", Cell::Null),
        ("wake", Cell::Time("-838:59:59".into())),
        ("span", Cell::Time("123:45:06.789".into())),
        ("since", Cell::Int(2026)),
        ("code", text("AB")),
        ("bio", text("Bio with ñandú 🦀 and 'quotes'")),
        ("avatar", Cell::Bytes(vec![0x00, 0xff, 0x10])),
        ("token", Cell::Bytes(vec![0xde, 0xad, 0xbe, 0xef])),
        ("fixed", Cell::Bytes(vec![1, 2, 3, 4])),
        ("status", text("active")),
        ("tags", text("a,c")),
        (
            "doc",
            // MariaDB's JSON is a LONGTEXT with a `json_valid` check: kept as written, and a result's
            // metadata cannot tell it from any other text.
            mysql_target::pick(
                Cell::Json(r#"{"k": [1, 2.5, "x"], "big": 12345678901234567890}"#.into()),
                text(r#"{"k": [1, 2.50, "x"], "big": 12345678901234567890}"#),
            ),
        ),
        ("name_len", Cell::Int(12)),
        ("email_domain", text("example.com")),
    ];
    for (column, cell) in expected {
        assert_eq!(value(0, column), cell, "{column}");
    }
    assert_eq!(value(1, "name"), text("Grace 🦀 Hopper"));
    assert_eq!(
        value(1, "ubig"),
        Cell::Decimal("9223372036854775808".into())
    );
    assert_eq!(value(1, "span"), Cell::Time("25:00:00.000".into()));
    assert_eq!(value(1, "avatar"), Cell::Bytes(Vec::new()));
    assert_eq!(value(1, "tags"), text(""));
    assert_eq!(
        value(0, "location"),
        Cell::Other {
            type_name: "geometry".into(),
            text: "POINT(1 2)".into(),
        }
    );
}

#[tokio::test]
#[ignore = "needs the MySQL container (docker compose up -d --wait)"]
async fn geometries_read_as_the_wkt_st_astext_prints() {
    let session = fixture().await;
    let shapes = [
        "ST_GeomFromText('POINT(10 20)', 4326)",
        "ST_GeomFromText('POINT(-70.6 -33.45)', 4326)",
        "ST_GeomFromText('POINT(1.5 -2.25)', 3857)",
        "ST_GeomFromText('POLYGON((0 0,1 0,1 1,0 0),(0.2 0.2,0.5 0.2,0.5 0.5,0.2 0.2))')",
        // MariaDB only parses (and prints) a multipoint's points bare.
        mysql_target::pick(
            "ST_GeomFromText('MULTIPOINT((1 2),(3 4))')",
            "ST_GeomFromText('MULTIPOINT(1 2,3 4)')",
        ),
        "ST_GeomFromText('MULTILINESTRING((0 0,1 1),(2 2,3 3))')",
        "ST_GeomFromText('MULTIPOLYGON(((0 0,1 0,1 1,0 0)),((5 5,6 5,6 6,5 5)))', 4326)",
        "ST_GeomFromText('GEOMETRYCOLLECTION(POINT(1 2),LINESTRING(0 0,1 1))')",
        "ST_GeomFromText('GEOMETRYCOLLECTION EMPTY')",
    ];
    for shape in shapes {
        let sql = format!("SELECT {shape} AS g, ST_SRID({shape}) AS srid, ST_AsText({shape}) AS t");
        let (_, rows) = query(session.as_ref(), &sql).await;
        let [
            Cell::Other { type_name, text },
            Cell::Int(srid),
            Cell::Text(expected),
        ] = rows[0].as_slice()
        else {
            panic!("{shape}: {:?}", rows[0]);
        };
        let expected = if *srid == 0 {
            expected.clone()
        } else {
            format!("SRID={srid};{expected}")
        };
        assert_eq!(type_name, "geometry", "{shape}");
        assert_eq!(text, &expected, "{shape}");
    }
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn zero_and_partial_dates_are_text_and_real_ones_are_dates() {
    let session = fixture().await;

    let (_, rows) = query(
        session.as_ref(),
        "SELECT d, dt, ts FROM legacy_dates ORDER BY id",
    )
    .await;

    assert_eq!(
        rows,
        [
            vec![
                Cell::Text("0000-00-00".into()),
                Cell::Text("0000-00-00 00:00:00".into()),
                Cell::Text("0000-00-00 00:00:00".into()),
            ],
            vec![
                Cell::Text("2026-00-15".into()),
                Cell::Text("2026-10-00 10:00:00".into()),
                Cell::Null,
            ],
            vec![
                Cell::Date("2026-10-21".into()),
                Cell::Timestamp("2026-10-21T10:00:00".into()),
                Cell::TimestampTz("2026-10-21T10:00:00+00:00".into()),
            ],
        ]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_sidebar_lists_tables_views_and_objects_of_the_database() {
    let session = fixture().await;

    let tree = session.schema().await.unwrap();
    let objects = session.schema_objects(SCHEMA).await.unwrap();

    let database = tree
        .schemas
        .iter()
        .find(|schema| schema.name == SCHEMA)
        .expect("the fixture database is listed");
    let tables: Vec<_> = database
        .tables
        .iter()
        // Other tests add their own tables (`edit_it_*`, `ddl_it_*`).
        .filter(|table| !table.name.contains("_it_"))
        .map(|table| (table.name.as_str(), table.kind))
        .collect();
    assert_eq!(
        tables,
        [
            ("active_customers", TableKind::View),
            ("customers", TableKind::Table),
            ("event_log", TableKind::Table),
            ("legacy_dates", TableKind::Table),
            ("order", TableKind::Table),
            ("orders", TableKind::Table),
        ]
    );
    let routines: Vec<_> = objects
        .routines
        .iter()
        .map(|routine| (routine.name.as_str(), routine.kind))
        .collect();
    assert_eq!(
        routines,
        [
            ("order_count", RoutineKind::Function),
            ("touch_customer", RoutineKind::Procedure),
            ("two_results", RoutineKind::Procedure),
        ]
    );
    let events: Vec<_> = objects
        .events
        .iter()
        .map(|event| event.name.as_str())
        .collect();
    assert_eq!(events, ["nightly", "purge_log"]);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn columns_of_odd_identifiers_keep_their_names_and_declared_types() {
    let session = fixture().await;

    let columns = session.columns(SCHEMA, "order").await.unwrap();

    let types: Vec<String> = columns
        .iter()
        .map(|column| mysql_target::declared(&column.type_name))
        .collect();
    let summary: Vec<_> = columns
        .iter()
        .zip(&types)
        .map(|(column, type_name)| {
            (
                column.name.as_str(),
                type_name.as_str(),
                column.is_primary_key,
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("select", "int", true),
            ("first name", "varchar(40)", false),
            ("we`ird", "varchar(40)", false),
            ("from", "date", false),
        ]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn browsing_sorts_and_filters_with_reserved_and_odd_column_names() {
    let session = fixture().await;
    let sorted = view(
        &[
            ("we`ird", SortDirection::Desc),
            ("first name", SortDirection::Asc),
        ],
        Some("`from` > '2000-01-01' AND `select` = 1"),
    );

    let (result, rows) = browse(session.as_ref(), "order", &sorted, 0, 10).await;

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][1], Cell::Text("with space".into()));
    assert!(result.editable);
    assert_eq!(result.key_columns, ["select"]);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn browsing_accepts_mysql_filter_syntax() {
    let session = fixture().await;
    let filters = [
        ("status = 'active' OR tags LIKE '%c%'", vec![1]),
        ("JSON_EXTRACT(doc, '$.k[0]') = 1", vec![1]),
        ("bio LIKE '%🦀%' -- a trailing comment", vec![1]),
        ("name = \"Ada Lovelace\"", vec![1]),
        ("# a hash comment\nid > 1", vec![2, 3]),
        ("flags = b'10100101'", vec![1]),
        ("FIND_IN_SET('c', tags)", vec![1]),
        ("token = X'DEADBEEF'", vec![1]),
        ("created_at >= '2038-01-01'", vec![3]),
    ];

    for (filter, expected) in filters {
        let (_, rows) = browse(
            session.as_ref(),
            "customers",
            &view(&[], Some(filter)),
            0,
            10,
        )
        .await;
        let ids: Vec<i64> = rows
            .iter()
            .map(|row| match row[0] {
                Cell::Int(id) => id,
                ref other => panic!("ids are ints, got {other:?}"),
            })
            .collect();
        assert_eq!(ids, expected, "{filter}");
    }
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn pages_of_a_composite_key_table_follow_the_key() {
    let session = fixture().await;
    let by_total = view(&[("total", SortDirection::Desc)], None);

    let (first, first_rows) = browse(session.as_ref(), "orders", &by_total, 0, 2).await;
    let (second, second_rows) = browse(session.as_ref(), "orders", &by_total, 2, 2).await;

    assert!(first.has_more && !second.has_more);
    assert_eq!(first.key_columns, ["customer_id", "order_no"]);
    let totals: Vec<_> = first_rows
        .iter()
        .chain(&second_rows)
        .map(|row| row[3].clone())
        .collect();
    assert_eq!(
        totals,
        [
            Cell::Decimal("20.00".into()),
            Cell::Decimal("10.50".into()),
            Cell::Decimal("0.00".into()),
        ]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_table_without_a_key_is_browsable_but_not_editable() {
    let session = fixture().await;

    let (result, rows) = browse(session.as_ref(), "event_log", &view(&[], None), 0, 10).await;
    let refused = edit(
        session.as_ref(),
        "event_log",
        &[PendingChange::Delete { key: Vec::new() }],
    )
    .await;

    assert_eq!(rows.len(), 2);
    assert!(!result.editable && !result.stable_order);
    assert!(matches!(
        refused,
        Err(ApplyEditsError::InvalidChange {
            source: EditError::MissingKey,
            ..
        })
    ));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn grid_edits_write_every_mysql_type() {
    let session = fixture().await;
    let session = session.as_ref();
    scratch_table(
        session,
        "edit_it_types",
        "id int PRIMARY KEY, b bit(8), b1 bit(1), e enum('x','y'), st set('a','b','c'), j json, bl blob, \
         d date, dt datetime(6), ts timestamp(3) NULL, tm time, y year, u bigint unsigned, dc decimal(10,2), \
         t varchar(20)",
        "(1, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL)",
    )
    .await;
    let set = pairs(&[
        ("b", Cell::Int(165)),
        ("b1", Cell::Int(1)),
        ("e", Cell::Text("y".into())),
        ("st", Cell::Text("a,c".into())),
        ("j", Cell::Json(r#"{"a": [1, "🦀"]}"#.into())),
        ("bl", Cell::Bytes(vec![0, 255])),
        ("d", Cell::Date("2026-10-21".into())),
        ("dt", Cell::Timestamp("2026-10-21T01:56:09.123456".into())),
        (
            "ts",
            Cell::TimestampTz("2026-10-21T01:56:09.500-03:00".into()),
        ),
        ("tm", Cell::Time("-838:59:59".into())),
        ("y", Cell::Int(2026)),
        ("u", Cell::Decimal("18446744073709551615".into())),
        ("dc", Cell::Decimal("1.5".into())),
        ("t", Cell::Text("ñandú 🦀".into())),
    ]);

    let total = edit(
        session,
        "edit_it_types",
        &[PendingChange::Update {
            key: pairs(&[("id", Cell::Int(1))]),
            set,
            defaults: Vec::new(),
        }],
    )
    .await
    .expect("the update applies");

    assert_eq!(total, 1);
    let (_, rows) = query(session, "SELECT * FROM edit_it_types").await;
    assert_eq!(
        rows,
        [vec![
            Cell::Int(1),
            Cell::Int(165),
            Cell::Int(1),
            Cell::Text("y".into()),
            Cell::Text("a,c".into()),
            // MariaDB's JSON is a LONGTEXT with a `json_valid` check; results cannot tell it from text.
            mysql_target::pick(
                Cell::Json(r#"{"a": [1, "🦀"]}"#.into()),
                Cell::Text(r#"{"a": [1, "🦀"]}"#.into()),
            ),
            Cell::Bytes(vec![0, 255]),
            Cell::Date("2026-10-21".into()),
            Cell::Timestamp("2026-10-21T01:56:09.123456".into()),
            Cell::TimestampTz("2026-10-21T04:56:09.500+00:00".into()),
            Cell::Time("-838:59:59".into()),
            Cell::Int(2026),
            Cell::Decimal("18446744073709551615".into()),
            Cell::Decimal("1.50".into()),
            Cell::Text("ñandú 🦀".into()),
        ]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn grid_edits_find_rows_by_composite_keys_of_any_type() {
    let session = fixture().await;
    let session = session.as_ref();
    scratch_table(
        session,
        "edit_it_keys",
        "ts timestamp(3) NOT NULL, dt datetime NOT NULL, u bigint unsigned NOT NULL, b bit(4) NOT NULL, \
         v varchar(10) NOT NULL, n int, PRIMARY KEY (ts, dt, u, b, v)",
        "('2026-10-21 01:56:09.500', '2026-10-21 01:56:09', 18446744073709551615, b'1010', 'Ab ', 1), \
         ('2026-10-21 01:56:09.500', '2026-10-21 01:56:09', 1, b'1010', 'Ab ', 1)",
    )
    .await;
    // The key exactly as the grid got it from the server.
    let (_, rows) = query(
        session,
        "SELECT ts, dt, u, b, v FROM edit_it_keys ORDER BY u DESC",
    )
    .await;
    let key = |row: &Row| {
        ["ts", "dt", "u", "b", "v"]
            .iter()
            .zip(row)
            .map(|(column, cell)| ((*column).to_owned(), cell.clone()))
            .collect::<Vec<_>>()
    };

    let total = edit(
        session,
        "edit_it_keys",
        &[
            PendingChange::Update {
                key: key(&rows[0]),
                set: pairs(&[("n", Cell::Int(2))]),
                defaults: Vec::new(),
            },
            PendingChange::Delete { key: key(&rows[1]) },
        ],
    )
    .await
    .expect("both rows are found by their keys");

    assert_eq!(total, 2);
    let (_, left) = query(session, "SELECT u, n FROM edit_it_keys").await;
    assert_eq!(
        left,
        [vec![
            Cell::Decimal("18446744073709551615".into()),
            Cell::Int(2)
        ]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn grid_edits_write_geometries_from_the_wkt_they_show() {
    let session = fixture().await;
    let session = session.as_ref();
    scratch_table(
        session,
        "edit_it_geo",
        // MariaDB declares a column's SRID with `REF_SYSTEM_ID`.
        mysql_target::pick(
            "id int PRIMARY KEY, plain geometry, place point SRID 4326",
            "id int PRIMARY KEY, plain geometry, place point REF_SYSTEM_ID=4326",
        ),
        "(1, ST_GeomFromText('POINT(1 2)'), ST_GeomFromText('POINT(10 20)', 4326))",
    )
    .await;
    let geometry = |text: &str| Cell::Other {
        type_name: "geometry".into(),
        text: text.into(),
    };

    let written = edit(
        session,
        "edit_it_geo",
        &[
            PendingChange::Update {
                key: pairs(&[("id", Cell::Int(1))]),
                set: pairs(&[
                    ("plain", geometry("LINESTRING(0 0,3 4)")),
                    ("place", geometry("SRID=4326;POINT(-33.45 -70.6)")),
                ]),
                defaults: Vec::new(),
            },
            PendingChange::Insert {
                values: pairs(&[
                    ("id", Cell::Int(2)),
                    ("place", geometry("SRID=4326;POINT(51.5 -0.12)")),
                ]),
            },
        ],
    )
    .await;

    assert_eq!(written.unwrap(), 2);
    // MariaDB has no `ST_Latitude`, and keeps coordinates in the order they are written.
    let first_axis = mysql_target::pick("ST_Latitude(place)", "ST_X(place)");
    let (_, rows) = query(
        session,
        &format!("SELECT plain, place, {first_axis} FROM edit_it_geo ORDER BY id"),
    )
    .await;
    assert_eq!(rows[0][0], geometry("LINESTRING(0 0,3 4)"));
    assert_eq!(rows[0][1], geometry("SRID=4326;POINT(-33.45 -70.6)"));
    // The first coordinate, as shown: the grid and `ST_GeomFromText` agree on the axis order.
    assert_eq!(rows[0][2], Cell::Float(-33.45));

    // MariaDB stores `REF_SYSTEM_ID` but does not check it, so it takes a geometry with another SRID.
    if mysql_target::is_mariadb() {
        return;
    }
    assert_eq!(rows[1][1], geometry("SRID=4326;POINT(51.5 -0.12)"));

    // A geometry without the column's SRID is refused by the server, and nothing is written.
    let refused = edit(
        session,
        "edit_it_geo",
        &[PendingChange::Update {
            key: pairs(&[("id", Cell::Int(2))]),
            set: pairs(&[("place", geometry("POINT(1 1)"))]),
            defaults: Vec::new(),
        }],
    )
    .await;
    assert!(refused.is_err(), "{refused:?}");
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn an_update_puts_a_column_back_to_its_default() {
    let session = fixture().await;
    let session = session.as_ref();
    scratch_table(
        session,
        "edit_it_back",
        "id int PRIMARY KEY, note varchar(10) DEFAULT 'new'",
        "(1, 'edited')",
    )
    .await;

    let written = edit(
        session,
        "edit_it_back",
        &[PendingChange::Update {
            key: pairs(&[("id", Cell::Int(1))]),
            set: Vec::new(),
            defaults: vec!["note".into()],
        }],
    )
    .await;

    assert_eq!(written.unwrap(), 1);
    let (_, rows) = query(session, "SELECT note FROM edit_it_back").await;
    assert_eq!(rows, vec![vec![Cell::Text("new".into())]]);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn an_insert_without_values_adds_a_row_of_defaults() {
    let session = fixture().await;
    let session = session.as_ref();
    run_script(
        session,
        "DROP TABLE IF EXISTS edit_it_defaults; \
         CREATE TABLE edit_it_defaults (id int AUTO_INCREMENT PRIMARY KEY, note varchar(10) DEFAULT 'new');",
    )
    .await;

    let written = edit(
        session,
        "edit_it_defaults",
        &[PendingChange::Insert { values: vec![] }],
    )
    .await;

    assert_eq!(written.unwrap(), 1);
    let (_, rows) = query(session, "SELECT id, note FROM edit_it_defaults").await;
    assert_eq!(rows, vec![vec![Cell::Int(1), Cell::Text("new".into())]]);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn grid_edits_insert_and_delete_in_a_reserved_word_table() {
    let session = fixture().await;
    let session = session.as_ref();
    run_script(
        session,
        "DROP TABLE IF EXISTS `edit_it_order`; CREATE TABLE `edit_it_order` LIKE `order`;",
    )
    .await;

    let inserted = edit(
        session,
        "edit_it_order",
        &[PendingChange::Insert {
            values: pairs(&[
                ("select", Cell::Int(7)),
                ("first name", Cell::Text("a".into())),
                ("we`ird", Cell::Text("b".into())),
                ("from", Cell::Date("2026-10-21".into())),
            ]),
        }],
    )
    .await;
    let deleted = edit(
        session,
        "edit_it_order",
        &[PendingChange::Delete {
            key: pairs(&[("select", Cell::Int(7))]),
        }],
    )
    .await;

    assert_eq!(inserted.unwrap(), 1);
    assert_eq!(deleted.unwrap(), 1);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn an_edit_that_keeps_the_value_still_counts_its_row() {
    let session = fixture().await;
    let session = session.as_ref();
    scratch_table(
        session,
        "edit_it_same",
        "id INT PRIMARY KEY, amount DECIMAL(10,2), note VARCHAR(10)",
        "(1, 1.5, NULL)",
    )
    .await;

    let updated = edit(
        session,
        "edit_it_same",
        &[PendingChange::Update {
            key: pairs(&[("id", Cell::Int(1))]),
            set: pairs(&[
                ("amount", Cell::Decimal("1.50".into())),
                ("note", Cell::Null),
            ]),
            defaults: Vec::new(),
        }],
    )
    .await;

    assert_eq!(updated.expect("the unchanged row still counts"), 1);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_rejected_edit_rolls_back_with_the_server_message() {
    let session = fixture().await;
    let session = session.as_ref();
    scratch_table(
        session,
        "edit_it_rollback",
        "id int PRIMARY KEY, e enum('x','y') NOT NULL",
        "(1, 'x'), (2, 'x')",
    )
    .await;

    let result = edit(
        session,
        "edit_it_rollback",
        &[
            PendingChange::Update {
                key: pairs(&[("id", Cell::Int(1))]),
                set: pairs(&[("e", Cell::Text("y".into()))]),
                defaults: Vec::new(),
            },
            PendingChange::Update {
                key: pairs(&[("id", Cell::Int(2))]),
                set: pairs(&[("e", Cell::Text("nope".into()))]),
                defaults: Vec::new(),
            },
        ],
    )
    .await;

    assert!(
        matches!(&result, Err(ApplyEditsError::ChangeFailed { index: 1, source: DriverError::Query { message, .. } }) if message.contains("'e'")),
        "{result:?}"
    );
    let (_, rows) = query(session, "SELECT e FROM edit_it_rollback ORDER BY id").await;
    assert_eq!(
        rows,
        [vec![Cell::Text("x".into())], vec![Cell::Text("x".into())]]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn structure_and_ddl_quote_odd_names_and_include_triggers() {
    let session = fixture().await;

    let order = session.table_structure(SCHEMA, "order").await.unwrap();
    let orders = session.table_structure(SCHEMA, "orders").await.unwrap();
    let view = session
        .table_structure(SCHEMA, "active_customers")
        .await
        .unwrap();

    assert!(
        order.ddl.starts_with("CREATE TABLE `order` ("),
        "{}",
        order.ddl
    );
    assert!(order.ddl.contains("`we``ird` varchar(40)"), "{}", order.ddl);
    assert_eq!(
        orders.primary_key.map(|key| key.columns),
        Some(vec!["customer_id".to_owned(), "order_no".to_owned()])
    );
    assert_eq!(orders.foreign_keys.len(), 1);
    assert_eq!(orders.triggers.len(), 1);
    assert!(
        orders.ddl.contains("CREATE TRIGGER `orders_total_check`"),
        "{}",
        orders.ddl
    );
    assert_eq!(view.kind, TableKind::View);
    assert!(view.view_definition.is_some());
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_ddl_of_a_table_with_triggers_runs_back_as_a_script() {
    let session = fixture().await;
    let orders = session.table_structure(SCHEMA, "orders").await.unwrap();
    let copy = orders
        .ddl
        .replace("`orders`", "`ddl_it_orders`")
        .replace("`orders_total_check`", "`ddl_it_check`")
        .replace("CONSTRAINT `orders_customer_fk`", "CONSTRAINT `ddl_it_fk`");
    let root = connect_as("root").await;

    run_script(
        root.as_ref(),
        &format!("USE {SCHEMA};\nDROP TABLE IF EXISTS ddl_it_orders;\n{copy}"),
    )
    .await;

    let copied = session
        .table_structure(SCHEMA, "ddl_it_orders")
        .await
        .unwrap();
    assert_eq!(copied.triggers.len(), 1);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_script_runs_statement_by_statement_including_bodies_and_calls() {
    let session = fixture().await;
    let script = "SET @n = 1;\n# comment; with a semicolon\nSELECT order_count(@n) AS orders; -- trailing\nCALL two_results();\n/*! SELECT 3 */;";

    let mut results = Vec::new();
    for span in split_statements(EngineKind::MySql, script) {
        let (_, rows) = query(session.as_ref(), span.text(script)).await;
        results.push(rows);
    }

    assert_eq!(
        results,
        [
            vec![],
            vec![vec![Cell::Int(2)]],
            // Only the first result set of a CALL is shown.
            vec![vec![Cell::Int(1)]],
            vec![vec![Cell::Int(3)]],
        ]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn show_warnings_reports_the_previous_statement() {
    let session = fixture().await;

    let summary = session
        .execute("SELECT 1/0", &[], &RecordingSink::default())
        .await
        .unwrap();
    let (_, warnings) = query(session.as_ref(), "SHOW WARNINGS").await;
    let (_, count) = query(session.as_ref(), "SHOW COUNT(*) WARNINGS").await;

    assert_eq!(summary.messages.len(), 1);
    assert_eq!(summary.messages[0].code.as_deref(), Some("1365"));
    assert_eq!(
        warnings,
        [vec![
            Cell::Text("Warning".into()),
            Cell::Int(1365),
            Cell::Text("Division by 0".into()),
        ]]
    );
    assert_eq!(count, [vec![Cell::Int(1)]]);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn use_and_time_zone_changes_follow_the_session() {
    let session = connect_as("oxbow").await;
    fixture().await;

    query(session.as_ref(), &format!("USE `{SCHEMA}`")).await;
    query(session.as_ref(), "SET time_zone = '-03:00'").await;
    let (_, rows) = query(
        session.as_ref(),
        "SELECT DATABASE(), created_at FROM customers WHERE id = 1",
    )
    .await;

    assert_eq!(
        rows,
        [vec![
            Cell::Text(SCHEMA.into()),
            Cell::TimestampTz("2026-10-21T01:56:09-03:00".into()),
        ]]
    );
    assert_eq!(session.time_zone().as_deref(), Some("-03:00"));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_whole_customers_table_exports_to_every_format() {
    let session = fixture().await;
    let dir = tempfile::tempdir().unwrap();
    let options = options_targeting(SCHEMA, "export_it_customers");

    for (format, extension) in FORMATS {
        let (_, written) = export_table_to_file(
            session.as_ref(),
            EngineKind::MySql,
            SCHEMA,
            "customers",
            format,
            extension,
            &options,
            dir.path(),
        )
        .await;
        assert_eq!(written, 3, "{format:?}");
    }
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
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn an_editor_result_from_one_table_is_edited_through_its_key() {
    let session = {
        let session = fixture().await;
        run_script(
            &*session,
            "DROP TABLE IF EXISTS edit_it_target; \
             CREATE TABLE edit_it_target (id BIGINT PRIMARY KEY, name TEXT); \
             INSERT INTO edit_it_target VALUES (1, 'first');",
        )
        .await;
        session
    };
    let sql = "SELECT id, name AS label FROM edit_it_target";

    let target = edit_target(
        EngineKind::MySql,
        sql,
        &editor_columns(&*session, sql).await,
    )
    .expect("one table with its key is editable");
    assert_eq!(target.table, "edit_it_target");
    assert_eq!(target.columns, ["id", "name"]);
    assert_eq!(target.key_columns, ["id"]);
    let table = TableRef {
        schema: Some(target.schema),
        table: target.table,
    };
    apply_edits(
        &*session,
        EngineKind::MySql,
        &table,
        &[PendingChange::Update {
            key: vec![("id".into(), Cell::Int(1))],
            set: vec![("name".into(), Cell::Text("edited".into()))],
            defaults: Vec::new(),
        }],
    )
    .await
    .unwrap();

    let computed = "SELECT id, upper(name) AS shout FROM edit_it_target";
    assert_eq!(
        edit_target(
            EngineKind::MySql,
            computed,
            &editor_columns(&*session, computed).await
        ),
        None
    );
    let sink = RecordingSink::default();
    session
        .execute("SELECT name FROM edit_it_target WHERE id = 1", &[], &sink)
        .await
        .unwrap();
    assert!(
        sink.events()
            .into_iter()
            .any(|event| matches!(event, SinkEvent::Rows(rows) if rows == vec![vec![Cell::Text("edited".into())]]))
    );
}
