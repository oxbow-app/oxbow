//! Backup and restore against a real MySQL on `localhost:33069` (or MariaDB, see `mysql_target`), as `root`
//! (password `oxbow`), so the tests create and drop their own databases. Each test backs a database up,
//! restores the file into a new one and compares the two: the statements that recreate them and every
//! table's rows. Run with the server up:
//!
//! `cargo test --all-features --test mysql_backup -- --ignored`

#![cfg(feature = "contract-tests")]

mod backup_support;
mod mysql_target;

use oxbow_lib::backup::{BackupError, BackupServiceError};
use oxbow_lib::domain::{BackupScope, Cell, ConnectionConfig, EngineKind, TlsMode};
use oxbow_lib::drivers::{Connector, Session};

use backup_support::{backup, plan, read_backup, restore, rows, run, run_script, table_rows};

const PASSWORD: &str = "oxbow";

/// Rows of the large table: enough text to need many `INSERT` statements and several pieces of the file.
const BIG_ROWS: usize = 60_000;

/// Tables that reference each other, a view that reads a view created after it, routines and a trigger
/// with bodies of several statements, and values that are easy to mangle.
const FIXTURE_SQL: &str = r#"
CREATE TABLE customers (
  id int NOT NULL AUTO_INCREMENT PRIMARY KEY,
  name varchar(200) NOT NULL,
  email varchar(200) UNIQUE,
  slug varchar(200) GENERATED ALWAYS AS (lower(replace(name, ' ', '-'))) STORED,
  initial char(1) GENERATED ALWAYS AS (left(name, 1)) VIRTUAL,
  mood enum('sad', 'it''s ok', 'happy') DEFAULT 'happy',
  favorite_order int,
  CONSTRAINT name_not_blank CHECK (char_length(name) > 0)
) COMMENT = 'People who buy; it''s quoted';
CREATE TABLE orders (
  no int NOT NULL AUTO_INCREMENT PRIMARY KEY,
  customer_id int NOT NULL,
  quantity int NOT NULL DEFAULT 1,
  placed_at timestamp(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
  KEY by_customer (customer_id),
  CONSTRAINT orders_customer FOREIGN KEY (customer_id) REFERENCES customers (id) ON DELETE CASCADE
) AUTO_INCREMENT = 500;
ALTER TABLE customers
  ADD CONSTRAINT favorite_fk FOREIGN KEY (favorite_order) REFERENCES orders (no);
CREATE TABLE `Odd ``Name` (
  `Id` bigint unsigned NOT NULL PRIMARY KEY,
  `select` text,
  bytes blob,
  fixed binary(4),
  bits bit(10),
  doc json,
  ratio double,
  small float,
  amount decimal(30,9),
  day date,
  moment datetime(3),
  span time(2),
  yr year,
  flags set('a', 'b', 'c'),
  spot point,
  latin varchar(20) CHARACTER SET latin1
);
CREATE TABLE big (id int NOT NULL PRIMARY KEY, body text NOT NULL);
CREATE TABLE digits (d int NOT NULL PRIMARY KEY);

CREATE VIEW top_customers AS SELECT 1 AS id;
CREATE VIEW base_customers AS SELECT id, name FROM customers;
CREATE OR REPLACE VIEW top_customers AS SELECT id FROM base_customers;

CREATE FUNCTION backup_double(n int) RETURNS int DETERMINISTIC RETURN n * 2;
DELIMITER ;;
CREATE PROCEDURE backup_reset(INOUT n int)
BEGIN
  SET n = 0;
  SET @backup_reset = 'it''s; done';
END ;;
CREATE TRIGGER orders_quantity BEFORE INSERT ON orders FOR EACH ROW
BEGIN
  IF NEW.quantity < 1 THEN
    SET NEW.quantity = 1;
  END IF;
END ;;
DELIMITER ;
CREATE EVENT backup_hourly ON SCHEDULE EVERY 1 HOUR DISABLE DO SET @backup_event = 1;

INSERT INTO customers (name, email, mood) VALUES
  ('Ann O''Brien', 'ANN@example.com', 'it''s ok'),
  ('Line
break \\ backslash', NULL, NULL),
  ('日本語 ñ 😀', 'x@example.com', 'sad');
INSERT INTO orders (customer_id, quantity, placed_at) VALUES
  (1, 3, '2026-03-01 10:00:00.123456'),
  (1, 0, '2026-03-02 23:59:59'),
  (3, 7, '1999-12-31 00:00:01');
UPDATE customers SET favorite_order = 500 WHERE id = 1;
INSERT INTO `Odd ``Name` VALUES
  (1, 'a', x'00ff10275c', x'01020304', b'1000000001', '{"k": [1, 2.50, null], "s": "it''s"}', 0.1, 1.1,
   123456789012345678901.123456789, '2026-02-28', '2026-02-28 12:34:56.789', '-838:59:59.00', 2026, 'a,c',
   ST_GeomFromText('POINT(1.5 -2.25)'), 'café'),
  (2, NULL, '', NULL, b'0', 'null', -1.7976931348623157e308, 3.4e38, 0, '1000-01-01', NULL, '00:00:00.01',
   1901, '', NULL, ''),
  (18446744073709551615, '', NULL, x'00000000', NULL, NULL, 1e-300, -1.5e-38, -0.000000001, '9999-12-31',
   '9999-12-31 23:59:59.999', NULL, NULL, NULL, NULL, NULL);
INSERT INTO digits VALUES (0), (1), (2), (3), (4), (5), (6), (7), (8), (9);
INSERT INTO big
  SELECT n, concat(repeat(md5(n), 6), '\n''', n)
  FROM (SELECT a.d + b.d * 10 + c.d * 100 + d.d * 1000 + e.d * 10000 + 1 AS n
        FROM digits a, digits b, digits c, digits d, digits e) numbers
  WHERE n <= 60000;
"#;

/// Only MariaDB has sequences as objects of their own.
const MARIADB_FIXTURE_SQL: &str = "
CREATE SEQUENCE ticket_no START WITH 100 INCREMENT BY 5 CACHE 1;
SELECT NEXTVAL(ticket_no);
SELECT NEXTVAL(ticket_no);
";

fn config(database: &str, read_only: bool) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-backup".into(),
        name: "Integration backup".into(),
        engine: mysql_target::engine(),
        host: "localhost".into(),
        port: mysql_target::port(),
        user: "root".into(),
        database: Some(database.into()),
        tls: TlsMode::Prefer,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only,
    }
}

async fn connect(database: &str) -> Box<dyn Session> {
    mysql_target::connector()
        .connect(&config(database, false), Some(PASSWORD))
        .await
        .expect("the integration database is reachable")
}

/// Drops `database` if a previous run left it and creates it again, empty.
async fn recreate(database: &str) {
    let server = connect("oxbow").await;
    run(
        server.as_ref(),
        &format!("DROP DATABASE IF EXISTS {database}"),
    )
    .await;
    server
        .create_database(database)
        .await
        .expect("the database is created");
}

/// A source database with the fixture, named after the test using it.
async fn source(database: &str) -> Box<dyn Session> {
    recreate(database).await;
    let session = connect(database).await;
    run_script(session.as_ref(), EngineKind::MySql, FIXTURE_SQL).await;
    if mysql_target::is_mariadb() {
        run_script(session.as_ref(), EngineKind::MySql, MARIADB_FIXTURE_SQL).await;
    }
    session
}

#[tokio::test]
#[ignore = "needs the compose databases"]
async fn a_backup_restored_into_a_new_database_is_the_same_database() {
    let original = source("backup_it_src").await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("backup.sql.gz");
    let scope = BackupScope::default();

    let contents = backup(original.as_ref(), &scope, &path).await;

    recreate("backup_it_dst").await;
    let copy = connect("backup_it_dst").await;
    assert_eq!(copy.relation_count().await.unwrap(), 0);
    restore(copy.as_ref(), mysql_target::engine(), &path)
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
    // Numbering goes on from where it was, and the routines and the views work in the new database.
    run(
        copy.as_ref(),
        "INSERT INTO orders (customer_id, quantity) VALUES (3, 0)",
    )
    .await;
    assert_eq!(
        rows(
            copy.as_ref(),
            "SELECT no, quantity FROM orders ORDER BY no DESC LIMIT 1"
        )
        .await,
        [vec![Cell::Int(503), Cell::Int(1)]]
    );
    assert_eq!(
        rows(
            copy.as_ref(),
            "SELECT backup_double(21), (SELECT count(*) FROM top_customers)"
        )
        .await,
        [vec![Cell::Int(42), Cell::Int(3)]]
    );
    if mysql_target::is_mariadb() {
        assert_eq!(
            rows(copy.as_ref(), "SELECT NEXTVAL(ticket_no)").await,
            [vec![Cell::Int(110)]]
        );
    }
}

#[tokio::test]
#[ignore = "needs the compose databases"]
async fn the_file_says_what_it_leaves_out_and_wraps_bodies_for_the_command_line_client() {
    let original = source("backup_it_file").await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("backup.sql.gz");

    let contents = backup(original.as_ref(), &BackupScope::default(), &path).await;

    let kinds: Vec<&str> = contents
        .not_exported
        .iter()
        .map(|item| item.kind.as_str())
        .collect();
    assert_eq!(kinds, ["definers", "privileges"]);
    let text = read_backup(&path);
    assert!(
        text.contains("\nDELIMITER ;;\nCREATE PROCEDURE `backup_reset`"),
        "{text}"
    );
    assert!(!text.contains("DEFINER="));
    assert!(text.contains("--   privileges users and grants: "));
}

#[tokio::test]
#[ignore = "needs the compose databases"]
async fn a_read_only_connection_can_be_backed_up() {
    drop(source("backup_it_read_only").await);
    let read_only = mysql_target::connector()
        .connect(&config("backup_it_read_only", true), Some(PASSWORD))
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("backup.sql.gz");

    let contents = backup(read_only.as_ref(), &BackupScope::default(), &path).await;

    assert_eq!(contents.tables, 5);
    assert!(std::fs::metadata(&path).unwrap().len() > 0);
}

#[tokio::test]
#[ignore = "needs the compose databases"]
async fn a_restore_that_fails_says_what_it_had_already_applied() {
    recreate("backup_it_failed").await;
    let target = connect("backup_it_failed").await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.sql");
    std::fs::write(
        &path,
        "CREATE TABLE a (id int PRIMARY KEY);\nINSERT INTO a VALUES (1);\nINSERT INTO a VALUES (2);\n\
         INSERT INTO a VALUES (1);\nCREATE TABLE b (id int);\n",
    )
    .unwrap();

    let error = restore(target.as_ref(), mysql_target::engine(), &path)
        .await
        .unwrap_err();

    let BackupServiceError::Backup(BackupError::RestoreFailed {
        statement,
        rolled_back,
        applied,
        ..
    }) = error
    else {
        panic!("{error:?}");
    };
    assert_eq!(statement, 4);
    assert!(!rolled_back);
    assert_eq!(
        applied,
        ["CREATE TABLE a", "INSERT INTO a VALUES (2 statements)"]
    );
    // MySQL cannot undo it: the table and the rows before the failure stay.
    assert_eq!(target.relation_count().await.unwrap(), 1);
}
