//! Editing triggers (`definitions`) on a real SQLite file. SQLite has no routines; a trigger is dropped and
//! created again in one transaction. No server needed.

#![cfg(feature = "contract-tests")]

use std::sync::Arc;

use oxbow_lib::connections::{ConnectionService, ConnectionStore};
use oxbow_lib::definitions::{
    DefinitionError, DefinitionOutcome, DefinitionService, replace_definition,
};
use oxbow_lib::domain::{ConnectionConfig, EngineKind, SchemaObjectKind, SchemaObjectRef, TlsMode};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::sqlite::SqliteConnector;
use oxbow_lib::drivers::{Connector, DriverRegistry, Session};
use oxbow_lib::secrets::{InMemorySecretStore, SecretStore};
use oxbow_lib::sessions::SessionServices;
use oxbow_lib::sql::split_statements;
use tempfile::NamedTempFile;

const ENGINE: EngineKind = EngineKind::Sqlite;

const FIXTURE_SQL: &str = r"
CREATE TABLE orders (id INTEGER PRIMARY KEY, total INTEGER, touched INTEGER DEFAULT 0);
CREATE TRIGGER orders_touch AFTER INSERT ON orders
BEGIN
  UPDATE orders SET touched = 1 WHERE id = NEW.id;
END;
";

fn config(file: &NamedTempFile, id: &str, read_only: bool) -> ConnectionConfig {
    ConnectionConfig {
        id: id.into(),
        name: "Integration SQLite".into(),
        engine: ENGINE,
        host: String::new(),
        port: 0,
        user: String::new(),
        database: Some(file.path().to_string_lossy().into_owned()),
        tls: TlsMode::Disable,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only,
    }
}

async fn fixture() -> (NamedTempFile, Box<dyn Session>) {
    let file = NamedTempFile::new().unwrap();
    let session = SqliteConnector::new()
        .connect(&config(&file, "it-sqlite-definitions", false), None)
        .await
        .unwrap();
    for span in split_statements(ENGINE, FIXTURE_SQL) {
        session
            .execute(span.text(FIXTURE_SQL), &[], &RecordingSink::default())
            .await
            .unwrap();
    }
    (file, session)
}

fn trigger() -> SchemaObjectRef {
    SchemaObjectRef {
        kind: SchemaObjectKind::Trigger,
        name: "orders_touch".into(),
        signature: None,
        table: Some("orders".into()),
    }
}

#[tokio::test]
async fn a_trigger_is_replaced() {
    let (_file, session) = fixture().await;
    let original = session.object_definition("main", &trigger()).await.unwrap();
    assert!(original.starts_with("CREATE TRIGGER orders_touch AFTER INSERT ON orders"));

    let edited = original.replace("touched = 1", "touched = 2");
    replace_definition(session.as_ref(), ENGINE, "main", &trigger(), &edited)
        .await
        .unwrap();

    let now = session.object_definition("main", &trigger()).await.unwrap();
    assert!(now.contains("touched = 2"), "{now}");
}

#[tokio::test]
async fn a_failed_trigger_names_its_line_and_keeps_the_old_one() {
    let (_file, session) = fixture().await;
    let original = session.object_definition("main", &trigger()).await.unwrap();
    let broken = original.replace("UPDATE orders", "UPDAT orders");

    let error = replace_definition(session.as_ref(), ENGINE, "main", &trigger(), &broken)
        .await
        .unwrap_err();

    let DefinitionError::Failed { line, outcome, .. } = error else {
        panic!("expected a failed definition, got {error:?}");
    };
    assert_eq!(outcome, DefinitionOutcome::Unchanged);
    assert_eq!(line, Some(3));
    assert_eq!(
        session.object_definition("main", &trigger()).await.unwrap(),
        original
    );
}

/// A session service with the file saved as `writable` and as `read-only`.
fn service(file: &NamedTempFile, dir: &tempfile::TempDir) -> SessionServices {
    let connections = Arc::new(ConnectionStore::new(dir.path().join("connections.json")));
    let secrets = Arc::new(InMemorySecretStore::new());
    let saved = ConnectionService::new(&connections, &*secrets);
    for (id, read_only) in [("writable", false), ("read-only", true)] {
        saved
            .save_connection(config(file, id, read_only), None, None)
            .unwrap();
    }
    let mut registry = DriverRegistry::default();
    registry.register(Arc::new(SqliteConnector::new()));
    SessionServices::builder(
        Arc::new(registry),
        connections,
        secrets as Arc<dyn SecretStore>,
    )
    .build()
}

#[tokio::test]
async fn apply_runs_beside_the_window_session_and_a_read_only_connection_refuses() {
    let (file, session) = fixture().await;
    let original = session.object_definition("main", &trigger()).await.unwrap();
    drop(session);
    let dir = tempfile::tempdir().unwrap();
    let sessions = service(&file, &dir);
    let definitions = DefinitionService::new(&sessions.pool);
    let edited = original.replace("touched = 1", "touched = 3");

    let read_only = sessions.pool.open("read-only").await.unwrap();
    let refused = definitions
        .apply(&read_only, "main", &trigger(), &edited)
        .await;
    let writable = sessions.pool.open("writable").await.unwrap();
    definitions
        .apply(&writable, "main", &trigger(), &edited)
        .await
        .unwrap();

    assert!(
        matches!(refused, Err(DefinitionError::ReadOnly)),
        "{refused:?}"
    );
    let now = sessions
        .catalog
        .object_definition(&writable, "main", &trigger())
        .await
        .unwrap();
    assert!(now.contains("touched = 3"), "{now}");
}
