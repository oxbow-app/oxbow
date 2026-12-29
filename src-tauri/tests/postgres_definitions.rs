//! Editing functions, procedures and triggers (`definitions::replace_definition`) against a real PostgreSQL on
//! `localhost:54329` (user, password and database `oxbow`). Each test has its own schema. Run with the server
//! up:
//!
//! `cargo test --all-features --test postgres_definitions -- --ignored`

#![cfg(feature = "contract-tests")]

use oxbow_lib::definitions::{DefinitionError, DefinitionOutcome, replace_definition};
use oxbow_lib::domain::{
    ConnectionConfig, DriverError, EngineKind, SchemaObjectKind, SchemaObjectRef, TlsMode,
};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::sql::split_statements;

const ENGINE: EngineKind = EngineKind::Postgres;

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-definitions".into(),
        name: "Integration definitions".into(),
        engine: ENGINE,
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
        .connect(&config(), Some("oxbow"))
        .await
        .expect("the integration database is reachable")
}

async fn run_script(session: &dyn Session, script: &str) {
    for span in split_statements(ENGINE, script) {
        let sql = span.text(script);
        session
            .execute(sql, &[], &RecordingSink::default())
            .await
            .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
    }
}

/// A fresh `schema` with a table `orders`, a function `next_total`, a trigger function and a trigger.
async fn fixture(schema: &str) -> Box<dyn Session> {
    let session = connect().await;
    let script = format!(
        r#"
DROP SCHEMA IF EXISTS {schema} CASCADE;
CREATE SCHEMA {schema};
CREATE TABLE {schema}.orders (id int PRIMARY KEY, total int, touched boolean DEFAULT false);
CREATE FUNCTION {schema}.next_total(n int) RETURNS int LANGUAGE sql AS $$ SELECT n + 1 $$;
CREATE FUNCTION {schema}.touch() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  NEW.touched := true;
  RETURN NEW;
END
$$;
CREATE TRIGGER orders_touch BEFORE INSERT ON {schema}.orders FOR EACH ROW EXECUTE FUNCTION {schema}.touch();
"#
    );
    run_script(session.as_ref(), &script).await;
    session
}

fn object(kind: SchemaObjectKind, name: &str, table: Option<&str>) -> SchemaObjectRef {
    SchemaObjectRef {
        kind,
        name: name.into(),
        signature: None,
        table: table.map(Into::into),
    }
}

async fn definition(session: &dyn Session, schema: &str, object: &SchemaObjectRef) -> String {
    session
        .object_definition(schema, object)
        .await
        .unwrap_or_else(|error| panic!("{object:?} definition failed: {error:?}"))
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_function_is_replaced_in_place() {
    let schema = "definitions_it_function";
    let session = fixture(schema).await;
    let function = object(SchemaObjectKind::Function, "next_total", None);
    let edited = definition(session.as_ref(), schema, &function)
        .await
        .replace("n + 1", "n + 10");

    replace_definition(session.as_ref(), ENGINE, schema, &function, &edited)
        .await
        .unwrap();

    assert!(
        definition(session.as_ref(), schema, &function)
            .await
            .contains("n + 10")
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_syntax_error_in_a_plpgsql_body_names_its_line_and_changes_nothing() {
    let schema = "definitions_it_plpgsql";
    let session = fixture(schema).await;
    let function = object(SchemaObjectKind::Function, "touch", None);
    let original = definition(session.as_ref(), schema, &function).await;
    let broken = original.replace("NEW.touched := true;", "NEW.touched := := true;");
    let broken_line = broken
        .lines()
        .position(|line| line.contains(":= :="))
        .expect("the broken line is in the body") as u32
        + 1;

    let error = replace_definition(session.as_ref(), ENGINE, schema, &function, &broken)
        .await
        .unwrap_err();

    let DefinitionError::Failed { line, outcome, .. } = error else {
        panic!("expected a failed definition, got {error:?}");
    };
    assert_eq!(outcome, DefinitionOutcome::Unchanged);
    assert_eq!(line, Some(broken_line));
    assert_eq!(
        definition(session.as_ref(), schema, &function).await,
        original
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_trigger_is_dropped_and_created_again_in_one_transaction() {
    let schema = "definitions_it_trigger";
    let session = fixture(schema).await;
    let trigger = object(SchemaObjectKind::Trigger, "orders_touch", Some("orders"));
    let original = definition(session.as_ref(), schema, &trigger).await;
    assert!(original.starts_with("CREATE TRIGGER orders_touch BEFORE INSERT"));

    let edited = original.replace("BEFORE INSERT", "BEFORE INSERT OR UPDATE");
    replace_definition(session.as_ref(), ENGINE, schema, &trigger, &edited)
        .await
        .unwrap();
    assert!(
        definition(session.as_ref(), schema, &trigger)
            .await
            .contains("BEFORE INSERT OR UPDATE")
    );

    let broken = original.replace("touch()", "missing_function()");
    let error = replace_definition(session.as_ref(), ENGINE, schema, &trigger, &broken)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        DefinitionError::Failed {
            outcome: DefinitionOutcome::Unchanged,
            source: DriverError::Query { .. },
            ..
        }
    ));
    assert!(
        definition(session.as_ref(), schema, &trigger)
            .await
            .contains("BEFORE INSERT OR UPDATE"),
        "the failed definition rolled back to the one before it"
    );
}
