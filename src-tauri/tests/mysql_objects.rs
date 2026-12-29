//! `schema_objects` and `object_definition` against a real MySQL on `localhost:33069` (user, password and
//! database `oxbow`). The fixture (`objects_it_*`) has a function, a procedure with `IN`/`OUT` arguments and a
//! compound body, and two events. With binary logging on, only a `SUPER` user may create functions, so they
//! are created as `root` (password `oxbow`, from `docker-compose.yml`): one with `oxbow` as definer, one
//! owned by `root` whose body `oxbow` cannot read. Run with the server up:
//!
//! `cargo test --all-features --test mysql_objects -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

use oxbow_lib::domain::{
    ConnectionConfig, DriverError, EngineKind, EventInfo, RoutineKind, SchemaObjectKind,
    SchemaObjectRef, SchemaObjects, TlsMode,
};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::{Connector, Session};
use oxbow_lib::sql::split_statements;
use tokio::sync::OnceCell;

const PASSWORD: &str = "oxbow";
const SCHEMA: &str = "oxbow";
const PREFIX: &str = "objects_it_";

const ROOT_FIXTURE_SQL: &str = r"
DROP FUNCTION IF EXISTS oxbow.objects_it_add;
CREATE DEFINER = `oxbow`@`%` FUNCTION oxbow.objects_it_add(a INT, b DECIMAL(10,2)) RETURNS DECIMAL(12,2)
  DETERMINISTIC RETURN a + b;
DROP FUNCTION IF EXISTS oxbow.objects_it_secret;
CREATE FUNCTION oxbow.objects_it_secret() RETURNS INT DETERMINISTIC RETURN 42;
";

const FIXTURE_SQL: &str = r"
DROP PROCEDURE IF EXISTS objects_it_total;
DELIMITER ;;
CREATE PROCEDURE objects_it_total(IN id INT, OUT amount DECIMAL(10,2))
BEGIN
  SET amount = id * 2;
  SET @last_total = amount;
END;;
DELIMITER ;
DROP EVENT IF EXISTS objects_it_daily;
CREATE EVENT objects_it_daily ON SCHEDULE EVERY 1 DAY DISABLE DO SET @objects_it = 1;
DROP EVENT IF EXISTS objects_it_once;
CREATE EVENT objects_it_once ON SCHEDULE AT '2030-01-01 00:00:00' DO SET @objects_it = 2;
";

/// The round-trip test's own objects.
const ROUND_TRIP_SQL: &str = r"
DROP PROCEDURE IF EXISTS objects_rt_total;
DELIMITER ;;
CREATE PROCEDURE objects_rt_total(IN id INT, OUT amount DECIMAL(10,2))
BEGIN
  SET amount = id * 2;
  SET @last_total = amount;
END;;
DELIMITER ;
DROP EVENT IF EXISTS objects_rt_hourly;
CREATE EVENT objects_rt_hourly ON SCHEDULE EVERY '1:30' HOUR_MINUTE DO SET @objects_rt = 1;
";

fn config(user: &str) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-objects".into(),
        name: "Integration objects".into(),
        engine: mysql_target::engine(),
        host: "localhost".into(),
        port: mysql_target::port(),
        user: user.into(),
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

async fn connect(user: &str) -> Box<dyn Session> {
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

/// Creates the fixture once for every test in this file.
async fn fixture() -> Box<dyn Session> {
    static CREATED: OnceCell<()> = OnceCell::const_new();
    let session = connect("oxbow").await;
    CREATED
        .get_or_init(|| async {
            run_script(connect("root").await.as_ref(), ROOT_FIXTURE_SQL).await;
            run_script(session.as_ref(), FIXTURE_SQL).await;
        })
        .await;
    session
}

/// The objects whose names start with `prefix`: other tests leave their own routines in the `oxbow`
/// database.
async fn objects(session: &dyn Session, prefix: &str) -> SchemaObjects {
    let mut objects = session
        .schema_objects(SCHEMA)
        .await
        .unwrap_or_else(|error| panic!("objects failed: {error:?}"));
    objects
        .routines
        .retain(|routine| routine.name.starts_with(prefix));
    objects
        .events
        .retain(|event| event.name.starts_with(prefix));
    objects
}

fn object(kind: SchemaObjectKind, name: &str) -> SchemaObjectRef {
    SchemaObjectRef {
        kind,
        name: name.into(),
        signature: None,
        table: None,
    }
}

async fn definition(session: &dyn Session, kind: SchemaObjectKind, name: &str) -> String {
    session
        .object_definition(SCHEMA, &object(kind, name))
        .await
        .unwrap_or_else(|error| panic!("{name} definition failed: {error:?}"))
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn routines_list_arguments_and_return_types() {
    let session = fixture().await;

    let objects = objects(session.as_ref(), PREFIX).await;

    let types: Vec<_> = objects
        .routines
        .iter()
        .map(|routine| {
            (
                mysql_target::declared(&routine.arguments),
                routine.return_type.as_deref().map(mysql_target::declared),
            )
        })
        .collect();
    let routines: Vec<_> = objects
        .routines
        .iter()
        .zip(&types)
        .map(|(routine, (arguments, return_type))| {
            (
                routine.name.as_str(),
                routine.kind,
                arguments.as_str(),
                routine.signature.as_str(),
                return_type.as_deref(),
                routine.language.as_str(),
            )
        })
        .collect();
    assert_eq!(
        routines,
        [
            (
                "objects_it_add",
                RoutineKind::Function,
                "a int, b decimal(10,2)",
                "",
                Some("decimal(12,2)"),
                "SQL"
            ),
            (
                "objects_it_secret",
                RoutineKind::Function,
                "",
                "",
                Some("int"),
                "SQL"
            ),
            (
                "objects_it_total",
                RoutineKind::Procedure,
                "IN id int, OUT amount decimal(10,2)",
                "",
                None,
                "SQL"
            ),
        ]
    );
    assert!(objects.sequences.is_empty());
    assert!(objects.enums.is_empty());
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn events_show_their_schedule_and_status() {
    let session = fixture().await;

    let objects = objects(session.as_ref(), PREFIX).await;

    assert_eq!(
        objects.events,
        [
            EventInfo {
                name: "objects_it_daily".into(),
                schedule: "EVERY 1 DAY".into(),
                enabled: false,
            },
            EventInfo {
                name: "objects_it_once".into(),
                schedule: "AT 2030-01-01 00:00:00".into(),
                enabled: true,
            },
        ]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_function_definition_is_its_show_create() {
    let session = fixture().await;

    let script = definition(
        session.as_ref(),
        SchemaObjectKind::Function,
        "objects_it_add",
    )
    .await;

    assert!(
        script.starts_with(
            "CREATE DEFINER=`oxbow`@`%` FUNCTION `objects_it_add`(a INT, b DECIMAL(10,2))"
        ),
        "{script}"
    );
    assert!(script.ends_with("RETURN a + b;"), "{script}");
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_definition_the_user_cannot_read_is_a_query_error() {
    let session = fixture().await;

    let result = session
        .object_definition(
            SCHEMA,
            &object(SchemaObjectKind::Function, "objects_it_secret"),
        )
        .await;

    // Since MariaDB 11.3, `ALL PRIVILEGES` on a database includes `SHOW CREATE ROUTINE`, so the test user
    // (who has them on `oxbow`) may read a routine someone else defined there.
    if mysql_target::is_mariadb() {
        assert!(result.is_ok(), "{result:?}");
        return;
    }
    assert!(
        matches!(result, Err(DriverError::Query { ref message, .. }) if message.contains("hidden")),
        "{result:?}"
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn missing_routines_and_engine_less_kinds_are_query_errors() {
    let session = fixture().await;

    let procedure = session
        .object_definition(
            SCHEMA,
            &object(SchemaObjectKind::Procedure, "objects_it_add"),
        )
        .await;
    let sequence = session
        .object_definition(
            SCHEMA,
            &object(SchemaObjectKind::Sequence, "objects_it_seq"),
        )
        .await;

    assert!(
        matches!(procedure, Err(DriverError::Query { code: Some(ref code), .. }) if code == "42000"),
        "{procedure:?}"
    );
    assert!(matches!(
        sequence,
        Err(DriverError::Query { code: None, .. })
    ));
}

/// A procedure and an event of their own (the other tests read the fixture in parallel), dropped and
/// recreated from their scripts: they must come back the same.
#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_scripts_recreate_the_objects() {
    let session = connect("oxbow").await;
    run_script(session.as_ref(), ROUND_TRIP_SQL).await;
    let before = objects(session.as_ref(), "objects_rt_").await;
    let procedure = definition(
        session.as_ref(),
        SchemaObjectKind::Procedure,
        "objects_rt_total",
    )
    .await;
    let event = definition(
        session.as_ref(),
        SchemaObjectKind::Event,
        "objects_rt_hourly",
    )
    .await;
    assert!(procedure.starts_with("DELIMITER ;;\n"), "{procedure}");
    assert_eq!(before.events[0].schedule, "EVERY '1:30' HOUR_MINUTE");

    run_script(
        session.as_ref(),
        &format!(
            "DROP PROCEDURE objects_rt_total;\nDROP EVENT objects_rt_hourly;\n{procedure}\n{event}"
        ),
    )
    .await;

    assert_eq!(objects(session.as_ref(), "objects_rt_").await, before);
    assert_eq!(
        definition(
            session.as_ref(),
            SchemaObjectKind::Procedure,
            "objects_rt_total"
        )
        .await,
        procedure
    );
}
