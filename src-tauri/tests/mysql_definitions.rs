//! Editing procedures and triggers (`definitions::replace_definition`) against a real MySQL on
//! `localhost:33069`, or MariaDB with `OXBOW_MYSQL_TARGET=mariadb` (user, password and database `oxbow`).
//! MySQL replaces them by dropping and creating them again, so a failed definition must leave the old one in
//! place. With binary logging on, only a `SUPER` user may create routines and triggers, so the tests log in as
//! `root` (password `oxbow`, from `docker-compose.yml`). Run with the server up:
//!
//! `cargo test --all-features --test mysql_definitions -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

use oxbow_lib::definitions::{DefinitionError, DefinitionOutcome, replace_definition};
use oxbow_lib::domain::{ConnectionConfig, SchemaObjectKind, SchemaObjectRef, TlsMode};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::sql::split_statements;
use tokio::sync::OnceCell;

const SCHEMA: &str = "oxbow";

const FIXTURE_SQL: &str = r"
DROP TABLE IF EXISTS definitions_it_orders;
CREATE TABLE definitions_it_orders (id INT PRIMARY KEY, total INT, touched INT DEFAULT 0);
DROP PROCEDURE IF EXISTS definitions_it_double;
DELIMITER ;;
CREATE PROCEDURE definitions_it_double(IN n INT, OUT result INT)
BEGIN
  SET result = n * 2;
END;;
DELIMITER ;
DROP PROCEDURE IF EXISTS definitions_it_broken;
CREATE PROCEDURE definitions_it_broken() SELECT 1;
DROP TRIGGER IF EXISTS definitions_it_touch;
CREATE TRIGGER definitions_it_touch BEFORE INSERT ON definitions_it_orders FOR EACH ROW SET NEW.touched = 1;
";

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-definitions".into(),
        name: "Integration definitions".into(),
        engine: mysql_target::engine(),
        host: "localhost".into(),
        port: mysql_target::port(),
        user: "root".into(),
        database: Some(SCHEMA.into()),
        tls: TlsMode::Prefer,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    }
}

async fn fixture() -> Box<dyn Session> {
    static CREATED: OnceCell<()> = OnceCell::const_new();
    let session = mysql_target::connector()
        .connect(&config(), Some("oxbow"))
        .await
        .expect("the integration database is reachable");
    CREATED
        .get_or_init(|| async {
            for span in split_statements(mysql_target::engine(), FIXTURE_SQL) {
                let sql = span.text(FIXTURE_SQL);
                session
                    .execute(sql, &[], &RecordingSink::default())
                    .await
                    .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
            }
        })
        .await;
    session
}

fn object(kind: SchemaObjectKind, name: &str) -> SchemaObjectRef {
    SchemaObjectRef {
        kind,
        name: name.into(),
        signature: None,
        table: Some("definitions_it_orders".into()),
    }
}

async fn definition(session: &dyn Session, object: &SchemaObjectRef) -> String {
    session
        .object_definition(SCHEMA, object)
        .await
        .unwrap_or_else(|error| panic!("{object:?} definition failed: {error:?}"))
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_procedure_with_a_compound_body_is_replaced() {
    let session = fixture().await;
    let procedure = object(SchemaObjectKind::Procedure, "definitions_it_double");
    let original = definition(session.as_ref(), &procedure).await;
    assert!(original.starts_with("DELIMITER ;;"), "{original}");
    let edited = original.replace("n * 2", "n * 3");

    replace_definition(
        session.as_ref(),
        mysql_target::engine(),
        SCHEMA,
        &procedure,
        &edited,
    )
    .await
    .unwrap();

    assert!(
        definition(session.as_ref(), &procedure)
            .await
            .contains("n * 3")
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_failed_definition_names_its_line_and_the_old_one_is_created_again() {
    let session = fixture().await;
    let procedure = object(SchemaObjectKind::Procedure, "definitions_it_broken");
    let original = definition(session.as_ref(), &procedure).await;
    let broken = original.replace("SELECT 1", "SELECT 1\nFROM WHERE");
    let broken_line = broken
        .lines()
        .position(|line| line.contains("FROM WHERE"))
        .expect("the broken line is in the body") as u32
        + 1;

    let error = replace_definition(
        session.as_ref(),
        mysql_target::engine(),
        SCHEMA,
        &procedure,
        &broken,
    )
    .await
    .unwrap_err();

    let DefinitionError::Failed { line, outcome, .. } = error else {
        panic!("expected a failed definition, got {error:?}");
    };
    assert_eq!(outcome, DefinitionOutcome::Restored);
    assert_eq!(line, Some(broken_line));
    assert_eq!(definition(session.as_ref(), &procedure).await, original);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_trigger_is_replaced() {
    let session = fixture().await;
    let trigger = object(SchemaObjectKind::Trigger, "definitions_it_touch");
    let original = definition(session.as_ref(), &trigger).await;
    assert!(original.contains("TRIGGER"), "{original}");
    let edited = original.replace("NEW.touched = 1", "NEW.touched = 2");

    replace_definition(
        session.as_ref(),
        mysql_target::engine(),
        SCHEMA,
        &trigger,
        &edited,
    )
    .await
    .unwrap();

    assert!(
        definition(session.as_ref(), &trigger)
            .await
            .contains("NEW.touched = 2")
    );
}
