//! Schema reads through the session.

use crate::domain::SchemaObjectRef;
use crate::sessions::*;

use super::fixture::*;

#[tokio::test]
async fn table_structure_reads_from_the_open_session() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let session_id = fx.pool.open("c1").await.unwrap();

    let structure = fx
        .catalog
        .table_structure(&session_id, "public", "items")
        .await
        .unwrap();

    assert_eq!(
        structure.primary_key.map(|key| key.columns),
        Some(vec!["id".to_owned()])
    );
}

#[tokio::test]
async fn schema_objects_and_definitions_read_from_the_open_session() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let session_id = fx.pool.open("c1").await.unwrap();

    let objects = fx
        .catalog
        .schema_objects(&session_id, "public")
        .await
        .unwrap();
    let routine = &objects.routines[0];
    let definition = fx
        .catalog
        .object_definition(
            &session_id,
            "public",
            &SchemaObjectRef {
                kind: routine.kind.into(),
                name: routine.name.clone(),
                signature: Some(routine.signature.clone()),
                table: None,
            },
        )
        .await
        .unwrap();

    assert!(definition.starts_with("CREATE FUNCTION public.add_one"));
}

#[tokio::test]
async fn schema_objects_of_an_unknown_session_fails() {
    let fx = Fixture::new();

    assert!(matches!(
        fx.catalog.schema_objects("nope", "public").await,
        Err(SessionError::SessionNotFound { .. })
    ));
}

#[tokio::test]
async fn table_structure_of_an_unknown_session_fails() {
    let fx = Fixture::new();

    assert!(matches!(
        fx.catalog.table_structure("nope", "public", "items").await,
        Err(SessionError::SessionNotFound { .. })
    ));
}

#[tokio::test]
async fn schema_and_columns_come_from_the_session() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let session_id = fx.pool.open("c1").await.unwrap();

    let schema = fx.catalog.schema(&session_id).await.unwrap();
    let columns = fx
        .catalog
        .columns(&session_id, "public", "items")
        .await
        .unwrap();

    assert_eq!(schema.schemas[0].tables[0].name, "items");
    assert_eq!(columns.len(), 2);
}

#[tokio::test]
async fn listing_databases_flags_the_current_one() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let session_id = fx.pool.open("c1").await.unwrap();

    let databases = fx.catalog.list_databases(&session_id).await.unwrap();

    let names: Vec<(&str, bool)> = databases
        .iter()
        .map(|database| (database.name.as_str(), database.is_current))
        .collect();
    assert_eq!(names, [("app", true), ("other", false)]);
}
