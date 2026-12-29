//! The Processes and Users tabs and the database list's New Database… and Drop Database….

use tauri::State;

use crate::commands::{CommandError, CommandFailure};
use crate::sql::ReadOnlyRefusal;
use crate::state::AppState;

use super::{
    AdminError, AdminOptions, AdminService, DatabaseChange, ProcessList, ServerUser, StopProcess,
    UserChange, UserGrant, UserRef,
};

impl From<AdminError> for CommandError {
    fn from(error: AdminError) -> Self {
        match error {
            AdminError::Refused(reason) => CommandFailure::AdminRefused { reason }.into(),
            AdminError::ReadOnly => CommandFailure::ReadOnlyConnection {
                reason: ReadOnlyRefusal::ChangesServer,
            }
            .into(),
            AdminError::Session(error) => error.into(),
            AdminError::Driver(error) => error.into(),
        }
    }
}

/// Opens a session beside `session_id` for a Processes or Users tab and returns its id; the tab closes it
/// with `close_session`.
#[tauri::command]
pub async fn open_admin_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<String, CommandError> {
    Ok(
        AdminService::new(&state.sessions.pool, &state.sessions.catalog)
            .open_session(&session_id)
            .await?,
    )
}

/// What the administration forms offer on the session's engine.
#[tauri::command]
pub fn admin_options(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<AdminOptions, CommandError> {
    Ok(AdminService::new(&state.sessions.pool, &state.sessions.catalog).options(&session_id)?)
}

/// The server's sessions, except the one reading them.
#[tauri::command]
pub async fn list_server_processes(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<ProcessList, CommandError> {
    Ok(
        AdminService::new(&state.sessions.pool, &state.sessions.catalog)
            .processes(&session_id)
            .await?,
    )
}

/// Stops the statement server session `process_id` runs; it stays connected.
#[tauri::command]
pub async fn cancel_server_query(
    state: State<'_, AppState>,
    session_id: String,
    process_id: i64,
) -> Result<(), CommandError> {
    Ok(
        AdminService::new(&state.sessions.pool, &state.sessions.catalog)
            .stop_process(&session_id, process_id, StopProcess::CancelQuery)
            .await?,
    )
}

/// Ends server session `process_id`; its open transaction rolls back.
#[tauri::command]
pub async fn kill_server_session(
    state: State<'_, AppState>,
    session_id: String,
    process_id: i64,
) -> Result<(), CommandError> {
    Ok(
        AdminService::new(&state.sessions.pool, &state.sessions.catalog)
            .stop_process(&session_id, process_id, StopProcess::KillSession)
            .await?,
    )
}

/// The statement `apply_database_change` would run.
#[tauri::command]
pub fn preview_database_change(
    state: State<'_, AppState>,
    session_id: String,
    change: DatabaseChange,
) -> Result<Vec<String>, CommandError> {
    Ok(
        AdminService::new(&state.sessions.pool, &state.sessions.catalog)
            .preview_database_change(&session_id, &change)?,
    )
}

/// Creates or drops a database of the session's server; never the one the session is in.
#[tauri::command]
pub async fn apply_database_change(
    state: State<'_, AppState>,
    session_id: String,
    change: DatabaseChange,
) -> Result<(), CommandError> {
    Ok(
        AdminService::new(&state.sessions.pool, &state.sessions.catalog)
            .apply_database_change(&session_id, &change)
            .await?,
    )
}

/// The server's users (PostgreSQL roles).
#[tauri::command]
pub async fn list_server_users(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<ServerUser>, CommandError> {
    Ok(
        AdminService::new(&state.sessions.pool, &state.sessions.catalog)
            .users(&session_id)
            .await?,
    )
}

/// What `user` was granted, by scope.
#[tauri::command]
pub async fn list_user_grants(
    state: State<'_, AppState>,
    session_id: String,
    user: UserRef,
) -> Result<Vec<UserGrant>, CommandError> {
    Ok(
        AdminService::new(&state.sessions.pool, &state.sessions.catalog)
            .user_grants(&session_id, &user)
            .await?,
    )
}

/// The statements `apply_user_change` would run, with the password hidden.
#[tauri::command]
pub async fn preview_user_change(
    state: State<'_, AppState>,
    session_id: String,
    change: UserChange,
) -> Result<Vec<String>, CommandError> {
    Ok(
        AdminService::new(&state.sessions.pool, &state.sessions.catalog)
            .preview_user_change(&session_id, &change)
            .await?,
    )
}

/// Creates a user, sets its password, or grants or revokes privileges. The password never reaches the query
/// history: the statements run here, not in the editor.
#[tauri::command]
pub async fn apply_user_change(
    state: State<'_, AppState>,
    session_id: String,
    change: UserChange,
) -> Result<(), CommandError> {
    Ok(
        AdminService::new(&state.sessions.pool, &state.sessions.catalog)
            .apply_user_change(&session_id, &change)
            .await?,
    )
}
