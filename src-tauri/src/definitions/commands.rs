//! The definition tab's Preview SQL and Apply.

use tauri::State;

use crate::commands::{CommandError, CommandFailure};
use crate::domain::SchemaObjectRef;
use crate::sql::ReadOnlyRefusal;
use crate::state::AppState;

use super::{DefinitionError, DefinitionService};

impl From<DefinitionError> for CommandError {
    fn from(error: DefinitionError) -> Self {
        match error {
            DefinitionError::Refused(reason) => CommandFailure::DefinitionRefused { reason }.into(),
            DefinitionError::ReadOnly => CommandFailure::ReadOnlyConnection {
                reason: ReadOnlyRefusal::ChangesSchema,
            }
            .into(),
            DefinitionError::Session(error) => error.into(),
            DefinitionError::Driver(error) => error.into(),
            DefinitionError::Failed {
                line,
                outcome,
                source,
            } => CommandFailure::DefinitionFailed {
                line,
                outcome,
                error: source,
            }
            .into(),
        }
    }
}

/// The statements `apply_object_definition` would run for `script`. Nothing is sent to the server.
#[tauri::command]
pub fn preview_object_definition(
    state: State<'_, AppState>,
    session_id: String,
    schema: String,
    object: SchemaObjectRef,
    script: String,
) -> Result<Vec<String>, CommandError> {
    Ok(DefinitionService::new(&state.sessions.pool).preview(
        &session_id,
        &schema,
        &object,
        &script,
    )?)
}

/// Replaces the definition of `object` (a function, procedure or trigger of `schema`) with `script`.
#[tauri::command]
pub async fn apply_object_definition(
    state: State<'_, AppState>,
    session_id: String,
    schema: String,
    object: SchemaObjectRef,
    script: String,
) -> Result<(), CommandError> {
    Ok(DefinitionService::new(&state.sessions.pool)
        .apply(&session_id, &schema, &object, &script)
        .await?)
}
