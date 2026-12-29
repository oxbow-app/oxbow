//! A schema's routines, sequences, enum types and events, and the SQL that recreates one of them. Apart
//! from `load_schema` so the sidebar loads them per schema, when the schema is opened.

use tauri::State;

use crate::domain::{SchemaObjectRef, SchemaObjects};
use crate::state::AppState;

use super::CommandError;

/// The objects of `schema` besides its tables and views. Lists an engine does not have come back empty.
#[tauri::command]
pub async fn load_schema_objects(
    state: State<'_, AppState>,
    session_id: String,
    schema: String,
) -> Result<SchemaObjects, CommandError> {
    Ok(state
        .sessions
        .catalog
        .schema_objects(&session_id, &schema)
        .await?)
}

/// The `CREATE` script of one object listed by `load_schema_objects`, for the read-only DDL viewer.
#[tauri::command]
pub async fn load_object_definition(
    state: State<'_, AppState>,
    session_id: String,
    schema: String,
    object: SchemaObjectRef,
) -> Result<String, CommandError> {
    Ok(state
        .sessions
        .catalog
        .object_definition(&session_id, &schema, &object)
        .await?)
}
