//! Saved connections. The commands are `async` so they stay off the main (UI) thread where Tauri runs
//! synchronous commands, and the ones that touch the Keychain run it on a blocking thread
//! (`AppState::with_connection_service`).

use tauri::State;

use crate::connections::ConnectionLayout;
use crate::domain::{ConnectionConfig, DriverError, UnreachableReason};
use crate::mcp::McpHost;
use crate::state::AppState;

use crate::commands::{CommandError, CommandFailure};

#[tauri::command]
pub async fn list_connections(
    state: State<'_, AppState>,
) -> Result<Vec<ConnectionConfig>, CommandError> {
    Ok(state.connection_service().list_connections()?)
}

/// The saved password of connection `id`, for the connection form to show (and reveal).
#[tauri::command]
pub async fn connection_password(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<String>, CommandError> {
    Ok(state
        .with_connection_service(move |service| service.password_for(&id))
        .await?)
}

/// The saved SSH password or key passphrase of connection `id`, for the connection form, like
/// `connection_password`.
#[tauri::command]
pub async fn connection_ssh_secret(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<String>, CommandError> {
    Ok(state
        .with_connection_service(move |service| service.saved_ssh_secret(&id))
        .await?)
}

/// Creates an empty database file at `path`, for an engine whose database is a file. An empty file is a valid
/// SQLite database. A file already there is left untouched, even after the save panel asked to replace it:
/// this must never destroy data.
#[tauri::command]
pub async fn create_database_file(path: String) -> Result<(), CommandError> {
    tokio::task::spawn_blocking(move || {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map(drop)
            .map_err(|error| DriverError::Unreachable {
                message: format!("could not create {path}: {error}"),
                reason: UnreachableReason::Other,
            })
    })
    .await
    .map_err(|error| DriverError::Unreachable {
        message: error.to_string(),
        reason: UnreachableReason::Other,
    })??;
    Ok(())
}

/// Saves `config`; with a `password` or `ssh_secret`, stores it in the Keychain, and an empty one deletes
/// it (see `ConnectionService::save_connection`).
#[tauri::command]
pub async fn save_connection(
    state: State<'_, AppState>,
    mcp: State<'_, McpHost>,
    config: ConnectionConfig,
    password: Option<String>,
    ssh_secret: Option<String>,
) -> Result<(), CommandError> {
    let id = config.id.clone();
    state
        .with_connection_service(move |service| {
            service.save_connection(config, password.as_deref(), ssh_secret.as_deref())
        })
        .await?;
    // An agent's session must not keep the old host, user or password.
    mcp.server.service().forget_session(&id).await;
    Ok(())
}

/// Saves a copy of connection `id` as `copy_id` named `name`, with copies of its password and SSH secret, and
/// returns it. MCP sharing is not copied: the copy starts unshared.
#[tauri::command]
pub async fn duplicate_connection(
    state: State<'_, AppState>,
    id: String,
    copy_id: String,
    name: String,
) -> Result<ConnectionConfig, CommandError> {
    let original = id.clone();
    let copy = state
        .with_connection_service(move |service| service.duplicate_connection(&id, &copy_id, &name))
        .await?;
    copy.ok_or_else(|| {
        CommandFailure::ConnectionNotFound {
            connection_id: original,
        }
        .into()
    })
}

/// How the connection list is arranged: its top-level order and its groups.
#[tauri::command]
pub async fn connection_layout(
    state: State<'_, AppState>,
) -> Result<ConnectionLayout, CommandError> {
    Ok(state.connection_service().layout()?)
}

/// Replaces the arrangement of the connection list, as the user moved, grouped, folded, renamed or deleted
/// its items.
#[tauri::command]
pub async fn save_connection_layout(
    state: State<'_, AppState>,
    layout: ConnectionLayout,
) -> Result<(), CommandError> {
    Ok(state.connection_service().save_layout(layout)?)
}

/// Deletes the connection and its secret and closes its open sessions.
#[tauri::command]
pub async fn delete_connection(
    state: State<'_, AppState>,
    mcp: State<'_, McpHost>,
    id: String,
) -> Result<(), CommandError> {
    state.sessions.pool.delete_connection(&id).await?;
    mcp.server.service().forget_session(&id).await;
    if let Err(error) = mcp.server.service().clear_user(&id).await {
        log::error!("could not drop the MCP user of a deleted connection: {error}");
    }
    if let Err(error) = mcp.server.service().access().forget(&id) {
        log::error!("could not drop the MCP sharing of a deleted connection: {error}");
    }
    Ok(())
}

/// Connects with `config` (through its SSH tunnel, if any) and disconnects. Without `password` or
/// `ssh_secret`, a saved connection with the same id uses its saved one.
#[tauri::command]
pub async fn test_connection(
    state: State<'_, AppState>,
    config: ConnectionConfig,
    password: Option<String>,
    ssh_secret: Option<String>,
) -> Result<(), CommandError> {
    Ok(state
        .sessions
        .connector
        .test_connection(&config, password.as_deref(), ssh_secret.as_deref())
        .await?)
}

/// Trusts `public_key` (OpenSSH format) as the host key of the SSH server `host:port`, after the user saw
/// its fingerprint in an `sshUnknownHostKey` error. It goes to Oxbow's own known hosts file; a key that
/// contradicts a recorded one is refused.
#[tauri::command]
pub async fn trust_ssh_host_key(
    state: State<'_, AppState>,
    host: String,
    port: u16,
    public_key: String,
) -> Result<(), CommandError> {
    Ok(state.known_hosts.trust(&host, port, &public_key)?)
}
