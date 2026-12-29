//! Backup and restore against a real PostgreSQL on `localhost:54329` (user and password `oxbow`, a
//! superuser, so the tests create and drop their own databases). Each test backs a database up, restores the
//! file into a new one and compares the two: the statements that recreate them and every table's rows.
//! Run with the server up:
//!
//! `cargo test --all-features --test postgres_backup -- --ignored`

#![cfg(feature = "contract-tests")]

mod backup_support;

use oxbow_lib::backup::{BackupError, BackupServiceError};
use oxbow_lib::domain::{BackupScope, Cell, ConnectionConfig, EngineKind, TlsMode};
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};

use backup_support::{backup, plan, read_backup, restore, rows, run, run_script, table_rows};

const PASSWORD: &str = "oxbow";
const ENGINE: EngineKind = EngineKind::Postgres;

/// Rows of the large table: enough text to need many `INSERT` statements and several pieces of the file.
const BIG_ROWS: i64 = 60_000;

/// Everything the backup knows how to recreate, with the orders a naive dump gets wrong: tables that
/// reference each other, a view created before the view it reads (replaced later), a function that takes
/// a table's row, a partitioned table, and values that are easy to mangle.
const FIXTURE_SQL: &str = r#"
CREATE SCHEMA shop;
CREATE SCHEMA "Odd Name";
CREATE EXTENSION IF NOT EXISTS citext SCHEMA public;

CREATE TYPE shop.mood AS ENUM ('sad', 'it''s ok', 'happy');
CREATE DOMAIN shop.positive AS integer DEFAULT 1 NOT NULL CONSTRAINT is_positive CHECK (VALUE > 0);
CREATE TYPE shop.money_amount AS (amount numeric(12,2), currency char(3));

CREATE SEQUENCE shop.ticket_no AS integer START WITH 100 INCREMENT BY 5;
SELECT nextval('shop.ticket_no');
SELECT nextval('shop.ticket_no');
CREATE SEQUENCE shop.untouched;

CREATE FUNCTION shop.slug(name text) RETURNS text LANGUAGE sql IMMUTABLE
  AS $$ SELECT lower(replace(name, ' ', '-')) $$;

CREATE TABLE shop.customers (
  id integer GENERATED ALWAYS AS IDENTITY (START WITH 10 INCREMENT BY 2) PRIMARY KEY,
  name text NOT NULL,
  email public.citext UNIQUE,
  slug text GENERATED ALWAYS AS (shop.slug(name)) STORED,
  mood shop.mood DEFAULT 'happy',
  favorite_order integer,
  CONSTRAINT name_not_blank CHECK (length(name) > 0)
);
COMMENT ON TABLE shop.customers IS 'People who buy; it''s quoted';
COMMENT ON COLUMN shop.customers.email IS 'Case-insensitive';

CREATE TABLE shop.orders (
  no serial PRIMARY KEY,
  customer_id integer NOT NULL REFERENCES shop.customers (id) ON DELETE CASCADE,
  quantity shop.positive,
  total shop.money_amount,
  placed_at timestamptz NOT NULL DEFAULT now(),
  tags text[] NOT NULL DEFAULT '{}'
);
ALTER TABLE shop.customers
  ADD CONSTRAINT favorite_fk FOREIGN KEY (favorite_order) REFERENCES shop.orders (no) DEFERRABLE;
CREATE INDEX orders_by_customer ON shop.orders (customer_id) WHERE quantity > 1;
CREATE UNIQUE INDEX customers_lower_name ON shop.customers (lower(name));

CREATE TABLE "Odd Name"."Mixed Case" (
  "Id" bigint PRIMARY KEY,
  "select" text,
  bytes bytea,
  doc jsonb,
  ratio double precision,
  small real,
  amount numeric,
  day date,
  moment timestamp,
  span interval,
  flag boolean,
  ident uuid,
  address inet,
  matrix integer[][]
);

CREATE TABLE shop.events (
  id bigint NOT NULL,
  happened date NOT NULL,
  note text,
  PRIMARY KEY (id, happened)
) PARTITION BY RANGE (happened);
CREATE TABLE shop.events_2025 PARTITION OF shop.events FOR VALUES FROM ('2025-01-01') TO ('2026-01-01');
CREATE TABLE shop.events_2026 PARTITION OF shop.events FOR VALUES FROM ('2026-01-01') TO ('2027-01-01');
CREATE INDEX events_by_note ON shop.events (note);

CREATE TABLE shop.big (id integer PRIMARY KEY, body text NOT NULL);

CREATE VIEW shop.top AS SELECT 1 AS id;
CREATE VIEW shop.base AS SELECT id, name FROM shop.customers;
CREATE OR REPLACE VIEW shop.top AS SELECT id FROM shop.base;
CREATE MATERIALIZED VIEW shop.totals AS
  SELECT customer_id, count(*) AS orders FROM shop.orders GROUP BY customer_id;
CREATE UNIQUE INDEX totals_by_customer ON shop.totals (customer_id);

CREATE FUNCTION shop.label(c shop.customers) RETURNS text LANGUAGE sql STABLE
  AS $$ SELECT c.name || ' <' || c.email || '>' $$;
CREATE FUNCTION shop.touch() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  NEW.placed_at := now();
  RETURN NEW;
END $$;
COMMENT ON FUNCTION shop.touch() IS 'Stamps the order';
CREATE PROCEDURE shop.reset(INOUT n integer) LANGUAGE plpgsql AS $$ BEGIN n := 0; END $$;
CREATE TRIGGER touch_orders BEFORE UPDATE ON shop.orders FOR EACH ROW EXECUTE FUNCTION shop.touch();

INSERT INTO shop.customers (name, email, mood) VALUES
  ('Ann O''Brien', 'ANN@example.com', 'it''s ok'),
  ('Line
break \ backslash', NULL, NULL),
  ('日本語 ñ 😀', 'x@example.com', 'sad');
INSERT INTO shop.orders (customer_id, quantity, total, placed_at, tags) VALUES
  (10, 3, ROW(19.90, 'EUR'), '2026-03-01 10:00:00+02', '{"a b","c,d","it''s"}'),
  (10, 1, NULL, '2026-03-02 23:59:59.123456-03', '{}'),
  (12, 7, ROW(0.01, 'USD'), '1999-12-31 00:00:00+00', '{NULL,"NULL"}');
UPDATE shop.customers SET favorite_order = 1 WHERE id = 10;
INSERT INTO "Odd Name"."Mixed Case" VALUES
  (1, 'a', '\x00ff10', '{"k": [1, 2.50, null], "s": "it''s"}', 0.1, 1.1, 12345678901234567890.123456789,
   '2026-02-28', '2026-02-28 12:34:56.789', '1 year 2 mons 3 days 04:05:06', true,
   '6f1b0a3e-8c2d-4e5f-9a7b-0c1d2e3f4a5b', '10.0.0.1/24', '{{1,2},{3,4}}'),
  (2, NULL, '', 'null', 'NaN', '-Infinity', 'NaN', 'infinity', '-infinity', '-00:00:01', false, NULL, '::1',
   '{}'),
  (9223372036854775807, '', NULL, NULL, 1e-300, 3.4028235e38, 0, '0001-01-01', NULL, NULL, NULL, NULL, NULL,
   NULL);
INSERT INTO shop.events VALUES (1, '2025-06-01', 'old'), (2, '2026-06-01', 'new');
REFRESH MATERIALIZED VIEW shop.totals;

CREATE AGGREGATE shop.total_of (integer) (SFUNC = int4pl, STYPE = integer, INITCOND = '0');
ALTER TABLE shop.orders ENABLE ROW LEVEL SECURITY;
CREATE POLICY own_orders ON shop.orders USING (true);
"#;

fn config(database: &str, read_only: bool) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-backup".into(),
        name: "Integration backup".into(),
        engine: ENGINE,
        host: "localhost".into(),
        port: 54329,
        user: "oxbow".into(),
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
    PostgresConnector::new()
        .connect(&config(database, false), Some(PASSWORD))
        .await
        .expect("the integration database is reachable")
}

/// Drops `database` if a previous run left it and creates it again, empty.
async fn recreate(database: &str) {
    let server = connect("oxbow").await;
    run(
        server.as_ref(),
        &format!("DROP DATABASE IF EXISTS {database} WITH (FORCE)"),
    )
    .await;
    server
        .create_database(database)
        .await
        .expect("the database is created");
}

/// A source database with the fixture and the large table, named after the test using it.
async fn source(database: &str) -> Box<dyn Session> {
    recreate(database).await;
    let session = connect(database).await;
    run_script(session.as_ref(), ENGINE, FIXTURE_SQL).await;
    run(
        session.as_ref(),
        &format!(
            "INSERT INTO shop.big SELECT n, repeat(md5(n::text), 6) || E'\\n''' || n \
             FROM generate_series(1, {BIG_ROWS}) AS n"
        ),
    )
    .await;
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
        .find(|(name, _)| name == "shop.big")
        .expect("the large table is in the backup");
    assert_eq!(big.1.len() as i64, BIG_ROWS);
    assert_eq!(
        contents.rows,
        original_rows
            .iter()
            .map(|(_, rows)| rows.len() as u64)
            .sum::<u64>()
    );
    // Sequences go on from where they were, the identity one included.
    assert_eq!(
        rows(
            copy.as_ref(),
            "SELECT nextval('shop.ticket_no'), nextval('shop.untouched')"
        )
        .await,
        [vec![Cell::Int(110), Cell::Int(1)]]
    );
    run(
        copy.as_ref(),
        "INSERT INTO shop.customers (name) VALUES ('Next')",
    )
    .await;
    assert_eq!(
        rows(
            copy.as_ref(),
            "SELECT id, slug FROM shop.customers WHERE name = 'Next'"
        )
        .await,
        [vec![Cell::Int(16), Cell::Text("next".into())]]
    );
    // The materialized view was filled, and the views read each other again.
    assert_eq!(
        rows(copy.as_ref(), "SELECT count(*) FROM shop.totals").await,
        [vec![Cell::Int(2)]]
    );
    assert_eq!(
        rows(copy.as_ref(), "SELECT count(*) FROM shop.top").await,
        [vec![Cell::Int(4)]]
    );
}

#[tokio::test]
#[ignore = "needs the compose databases"]
async fn what_the_backup_leaves_out_is_named_in_the_summary_and_in_the_file() {
    let original = source("backup_it_skipped").await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("backup.sql.gz");

    let contents = backup(original.as_ref(), &BackupScope::default(), &path).await;

    let named: Vec<(&str, &str)> = contents
        .not_exported
        .iter()
        .map(|item| (item.kind.as_str(), item.name.as_str()))
        .collect();
    assert_eq!(
        named,
        [
            ("aggregate", "shop.total_of"),
            ("policy", "shop.orders.own_orders"),
            ("privileges", "owners and grants"),
        ]
    );
    let text = read_backup(&path);
    assert!(text.contains("--   aggregate shop.total_of: aggregates are not exported\n"));
    assert!(
        text.contains("--   policy shop.orders.own_orders: row-level security is not exported\n")
    );
}

#[tokio::test]
#[ignore = "needs the compose databases"]
async fn a_backup_of_one_schema_holds_only_that_schema() {
    let original = source("backup_it_schema").await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("schema.sql.gz");
    let scope = BackupScope {
        schema: Some("Odd Name".into()),
    };

    let contents = backup(original.as_ref(), &scope, &path).await;

    assert_eq!((contents.tables, contents.rows), (1, 3));
    let text = read_backup(&path);
    assert!(text.contains("CREATE SCHEMA IF NOT EXISTS \"Odd Name\";"));
    assert!(!text.contains("shop."), "{text}");

    recreate("backup_it_schema_dst").await;
    let copy = connect("backup_it_schema_dst").await;
    restore(copy.as_ref(), ENGINE, &path).await.unwrap();
    assert_eq!(
        table_rows(copy.as_ref(), &scope).await,
        table_rows(original.as_ref(), &scope).await
    );
}

#[tokio::test]
#[ignore = "needs the compose databases"]
async fn a_read_only_connection_can_be_backed_up() {
    drop(source("backup_it_read_only").await);
    let read_only = PostgresConnector::new()
        .connect(&config("backup_it_read_only", true), Some(PASSWORD))
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("backup.sql.gz");

    let contents = backup(read_only.as_ref(), &BackupScope::default(), &path).await;

    assert_eq!(contents.tables, 6);
    assert!(std::fs::metadata(&path).unwrap().len() > 0);
}

#[tokio::test]
#[ignore = "needs the compose databases"]
async fn a_restore_that_fails_leaves_the_database_empty() {
    recreate("backup_it_failed").await;
    let target = connect("backup_it_failed").await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.sql");
    std::fs::write(
        &path,
        "CREATE TABLE a (id integer PRIMARY KEY);\nINSERT INTO a VALUES (1);\nCOMMIT;\n\
         INSERT INTO a VALUES (1);\nCREATE TABLE b (id integer);\n",
    )
    .unwrap();

    let error = restore(target.as_ref(), ENGINE, &path).await.unwrap_err();

    let BackupServiceError::Backup(BackupError::RestoreFailed {
        statement,
        excerpt,
        rolled_back,
        applied,
        ..
    }) = error
    else {
        panic!("{error:?}");
    };
    assert_eq!((statement, excerpt.as_str()), (3, "INSERT INTO a VALUES"));
    assert!(rolled_back);
    assert!(applied.is_empty());
    assert_eq!(target.relation_count().await.unwrap(), 0);
}
