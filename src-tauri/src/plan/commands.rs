//! The Plan tab's command.

use tauri::State;

use crate::commands::CommandError;
use crate::state::AppState;

use super::{QueryPlan, explain};

/// The plan of one statement. With `analyze` the statement runs and the plan carries its real rows and
/// times; that is refused (`explainRefused`) for anything but a read, and without it nothing runs.
/// `default_schema` is the schema unqualified table names resolve to, used to size the tables the plan
/// scans in full. Stop (`cancel_statement`) ends a plan that is running its statement.
#[tauri::command]
pub async fn explain_statement(
    state: State<'_, AppState>,
    session_id: String,
    sql: String,
    analyze: bool,
    default_schema: Option<String>,
) -> Result<QueryPlan, CommandError> {
    Ok(explain(
        &state.sessions.pool,
        &state.sessions.runner,
        &state.sessions.catalog,
        &session_id,
        &sql,
        analyze,
        default_schema.as_deref(),
    )
    .await?)
}
