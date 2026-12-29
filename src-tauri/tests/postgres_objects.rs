//! `schema_objects` and `object_definition` against a real PostgreSQL on `localhost:54329` (user, password
//! and database `oxbow`). The fixture schema `objects_it` has overloaded functions, a procedure, sequences
//! (standalone, `serial` and identity), enum types and the `citext` extension, whose functions must not be
//! listed; the round-trip test runs the scripts in a second schema and reads it back. Run with the server up:
//!
//! `cargo test --all-features --test postgres_objects -- --ignored`

#![cfg(feature = "contract-tests")]

use oxbow_lib::domain::{
    ConnectionConfig, DriverError, EngineKind, RoutineKind, SchemaObjectKind, SchemaObjectRef,
    SchemaObjects, TlsMode,
};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::sql::split_statements;
use tokio::sync::OnceCell;

const PASSWORD: &str = "oxbow";
const SCHEMA: &str = "objects_it";
const COPY_SCHEMA: &str = "objects_it_copy";

const FIXTURE_SQL: &str = r#"
DROP SCHEMA IF EXISTS objects_it_copy CASCADE;
DROP SCHEMA IF EXISTS objects_it CASCADE;
CREATE SCHEMA objects_it;
CREATE EXTENSION IF NOT EXISTS citext SCHEMA objects_it;
CREATE TYPE objects_it.mood AS ENUM ('sad', 'it''s ok', 'happy');
COMMENT ON TYPE objects_it.mood IS 'How it feels';
CREATE TYPE objects_it.nothing AS ENUM ();
CREATE SEQUENCE objects_it.order_no AS integer START WITH 100 INCREMENT BY 5 CYCLE;
COMMENT ON SEQUENCE objects_it.order_no IS 'Order numbers';
SELECT nextval('objects_it.order_no');
CREATE SEQUENCE objects_it.untouched;
CREATE TABLE objects_it.orders (
  no serial,
  id integer GENERATED ALWAYS AS IDENTITY
);
CREATE FUNCTION objects_it.add(a integer, b integer DEFAULT 1) RETURNS integer
  LANGUAGE sql IMMUTABLE AS 'SELECT a + b';
CREATE FUNCTION objects_it.add(a text, b text) RETURNS text LANGUAGE sql AS 'SELECT a || b';
COMMENT ON FUNCTION objects_it.add(integer, integer) IS 'Adds one by default';
CREATE FUNCTION objects_it.moods() RETURNS SETOF objects_it.mood LANGUAGE sql
  AS $$ SELECT unnest(enum_range(NULL::objects_it.mood)) $$;
CREATE PROCEDURE objects_it.reset(INOUT n integer) LANGUAGE plpgsql AS $$ BEGIN n := 0; END $$;
"#;

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-objects".into(),
        name: "Integration objects".into(),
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
    }
}

async fn connect() -> Box<dyn Session> {
    PostgresConnector::new()
        .connect(&config(), Some(PASSWORD))
        .await
        .expect("the integration database is reachable")
}

async fn run_script(session: &dyn Session, script: &str) {
    for span in split_statements(EngineKind::Postgres, script) {
        let sql = span.text(script);
        session
            .execute(sql, &[], &RecordingSink::default())
            .await
            .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
    }
}

/// Creates the fixture schema once for every test in this file.
async fn fixture() -> Box<dyn Session> {
    static CREATED: OnceCell<()> = OnceCell::const_new();
    let session = connect().await;
    CREATED
        .get_or_init(|| async { run_script(session.as_ref(), FIXTURE_SQL).await })
        .await;
    session
}

async fn objects(session: &dyn Session, schema: &str) -> SchemaObjects {
    session
        .schema_objects(schema)
        .await
        .unwrap_or_else(|error| panic!("{schema} objects failed: {error:?}"))
}

fn object(kind: SchemaObjectKind, name: &str, signature: Option<&str>) -> SchemaObjectRef {
    SchemaObjectRef {
        kind,
        name: name.into(),
        signature: signature.map(Into::into),
        table: None,
    }
}

async fn definition(session: &dyn Session, object: &SchemaObjectRef) -> String {
    session
        .object_definition(SCHEMA, object)
        .await
        .unwrap_or_else(|error| panic!("{object:?} definition failed: {error:?}"))
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn routines_list_overloads_arguments_and_results_without_extension_functions() {
    let session = fixture().await;

    let objects = objects(session.as_ref(), SCHEMA).await;

    let routines: Vec<_> = objects
        .routines
        .iter()
        .map(|routine| {
            (
                routine.name.as_str(),
                routine.kind,
                routine.arguments.as_str(),
                routine.signature.as_str(),
                routine.return_type.as_deref(),
                routine.language.as_str(),
            )
        })
        .collect();
    assert_eq!(
        routines,
        [
            (
                "add",
                RoutineKind::Function,
                "a integer, b integer DEFAULT 1",
                "integer, integer",
                Some("integer"),
                "sql"
            ),
            (
                "add",
                RoutineKind::Function,
                "a text, b text",
                "text, text",
                Some("text"),
                "sql"
            ),
            (
                "moods",
                RoutineKind::Function,
                "",
                "",
                Some("SETOF objects_it.mood"),
                "sql"
            ),
            (
                "reset",
                RoutineKind::Procedure,
                "INOUT n integer",
                "integer",
                None,
                "plpgsql"
            ),
        ]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn sequences_show_owner_and_last_value_without_identity_sequences() {
    let session = fixture().await;

    let objects = objects(session.as_ref(), SCHEMA).await;

    let sequences: Vec<_> = objects
        .sequences
        .iter()
        .map(|sequence| {
            (
                sequence.name.as_str(),
                sequence.data_type.as_str(),
                sequence.increment.as_str(),
                sequence.last_value.as_deref(),
                sequence.owned_by.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        sequences,
        [
            ("order_no", "integer", "5", Some("100"), None),
            ("orders_no_seq", "integer", "1", None, Some("orders.no")),
            ("untouched", "bigint", "1", None, None),
        ]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn enums_list_their_labels_in_declaration_order() {
    let session = fixture().await;

    let objects = objects(session.as_ref(), SCHEMA).await;

    let enums: Vec<_> = objects
        .enums
        .iter()
        .map(|item| (item.name.as_str(), item.labels.clone()))
        .collect();
    assert_eq!(
        enums,
        [
            (
                "mood",
                vec!["sad".to_owned(), "it's ok".into(), "happy".into()]
            ),
            ("nothing", vec![]),
        ]
    );
    assert!(objects.events.is_empty());
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_schema_that_does_not_exist_has_no_objects() {
    let session = fixture().await;

    assert_eq!(
        objects(session.as_ref(), "objects_it_nope").await,
        SchemaObjects::default()
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_function_definition_picks_the_overload_and_adds_its_comment() {
    let session = fixture().await;

    let script = definition(
        session.as_ref(),
        &object(SchemaObjectKind::Function, "add", Some("integer, integer")),
    )
    .await;

    assert!(
        script.starts_with(
            "CREATE OR REPLACE FUNCTION objects_it.add(a integer, b integer DEFAULT 1)"
        ),
        "{script}"
    );
    assert!(script.contains("SELECT a + b"), "{script}");
    assert!(
        script.ends_with(
            ";\n\nCOMMENT ON FUNCTION objects_it.add(a integer, b integer) IS 'Adds one by default';"
        ),
        "{script}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn an_overloaded_name_without_signature_is_ambiguous() {
    let session = fixture().await;

    let result = session
        .object_definition(SCHEMA, &object(SchemaObjectKind::Function, "add", None))
        .await;

    assert!(
        matches!(result, Err(DriverError::Query { code: Some(ref code), .. }) if code == "42725"),
        "{result:?}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_procedure_is_not_found_as_a_function() {
    let session = fixture().await;

    let result = session
        .object_definition(SCHEMA, &object(SchemaObjectKind::Function, "reset", None))
        .await;

    assert!(
        matches!(result, Err(DriverError::Query { code: Some(ref code), .. }) if code == "42883"),
        "{result:?}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn missing_sequences_and_types_report_their_sqlstate() {
    let session = fixture().await;

    let sequence = session
        .object_definition(SCHEMA, &object(SchemaObjectKind::Sequence, "nope", None))
        .await;
    let enumeration = session
        .object_definition(SCHEMA, &object(SchemaObjectKind::Enum, "nope", None))
        .await;
    let event = session
        .object_definition(SCHEMA, &object(SchemaObjectKind::Event, "nope", None))
        .await;

    assert!(
        matches!(sequence, Err(DriverError::Query { code: Some(ref code), .. }) if code == "42P01")
    );
    assert!(
        matches!(enumeration, Err(DriverError::Query { code: Some(ref code), .. }) if code == "42704")
    );
    assert!(matches!(event, Err(DriverError::Query { code: None, .. })));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn an_owned_sequence_script_keeps_its_owner() {
    let session = fixture().await;

    let script = definition(
        session.as_ref(),
        &object(SchemaObjectKind::Sequence, "orders_no_seq", None),
    )
    .await;

    assert!(
        script.ends_with("ALTER SEQUENCE objects_it.orders_no_seq OWNED BY objects_it.orders.no;"),
        "{script}"
    );
}

/// Runs every standalone object's script in a copy schema: it must recreate the same objects.
#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn the_scripts_recreate_the_objects() {
    let session = fixture().await;
    let original = objects(session.as_ref(), SCHEMA).await;
    let mut scripts = Vec::new();
    for routine in &original.routines {
        let reference = SchemaObjectRef {
            kind: routine.kind.into(),
            name: routine.name.clone(),
            signature: Some(routine.signature.clone()),
            table: None,
        };
        scripts.push(definition(session.as_ref(), &reference).await);
    }
    for name in ["order_no", "untouched"] {
        scripts.push(
            definition(
                session.as_ref(),
                &object(SchemaObjectKind::Sequence, name, None),
            )
            .await,
        );
    }
    // Types first: `moods()` returns one.
    for item in original.enums.iter().rev() {
        let script = definition(
            session.as_ref(),
            &object(SchemaObjectKind::Enum, &item.name, None),
        )
        .await;
        scripts.insert(0, script);
    }

    let copy = format!(
        "CREATE SCHEMA {COPY_SCHEMA};\n{}",
        scripts
            .join("\n\n")
            .replace("objects_it.", "objects_it_copy.")
    );
    run_script(session.as_ref(), &copy).await;
    let recreated = objects(session.as_ref(), COPY_SCHEMA).await;
    run_script(session.as_ref(), "DROP SCHEMA objects_it_copy CASCADE").await;

    let mut expected_routines = original.routines.clone();
    for routine in &mut expected_routines {
        routine.return_type = routine
            .return_type
            .as_ref()
            .map(|result| result.replace("objects_it.", "objects_it_copy."));
    }
    assert_eq!(recreated.routines, expected_routines);
    assert_eq!(recreated.enums, original.enums);
    let sequences: Vec<_> = recreated
        .sequences
        .iter()
        .map(|sequence| {
            (
                sequence.name.as_str(),
                sequence.data_type.as_str(),
                sequence.increment.as_str(),
            )
        })
        .collect();
    assert_eq!(
        sequences,
        [("order_no", "integer", "5"), ("untouched", "bigint", "1")]
    );
}
