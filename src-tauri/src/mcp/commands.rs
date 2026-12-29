//! The MCP tab of Settings: the server switch, what each connection shares, the activity and the
//! registration in each client (Claude Code, and the apps of `McpApp`).

use std::net::IpAddr;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Runtime, State};

use crate::domain::{EngineKind, LoginPrivileges};
use crate::mcp::{
    AccountClient, AccountFolder, ActivityEntry, ActivityListener, CallListener, ClientsListener,
    ConnectionAccess, CreateUserError, HiddenObjects, InstallError, McpApp, McpHost,
    ProposalListener, QueryDraftListener, Registration, add_to_claude_code, claude_code_command,
    claude_code_config_path, claude_code_registration, remove_from_claude_code,
};
use crate::state::AppState;

use crate::commands::{CommandError, CommandFailure};

/// An `ActivityEntry` payload, for each tool call as it ends.
pub const MCP_ACTIVITY_EVENT: &str = "mcp-activity";
/// The names of the connected clients (`string[]`), whenever they change.
pub const MCP_CLIENTS_EVENT: &str = "mcp-clients";
/// A `ChangeProposal` payload, for each accepted `propose_changes`.
pub const MCP_CHANGE_PROPOSAL_EVENT: &str = "mcp-change-proposal";
/// A `QueryDraft` payload, for each accepted `open_query`.
pub const MCP_QUERY_DRAFT_EVENT: &str = "mcp-query-draft";
/// A tool call started or ended (`mcp::CallEvent`).
pub const MCP_CALL_EVENT: &str = "mcp-call";

/// Activity entries the Settings list shows at most.
const ACTIVITY_LIMIT: usize = 200;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpConnectionRow {
    pub id: String,
    pub name: String,
    pub engine: EngineKind,
    /// On this Mac without a tunnel; Settings warns about sharing the others.
    pub local: bool,
    pub access: ConnectionAccess,
    /// The name of the separate database user the MCP logs in as, or `None` for the connection's own user.
    /// Its password never leaves the Keychain.
    pub mcp_user: Option<String>,
    /// The tables and columns hidden from agents on it.
    pub hidden: HiddenObjects,
    /// Protected: agents never change its rows directly (no Read & Write).
    pub protected: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatus {
    pub enabled: bool,
    /// Names of the clients connected to the server right now.
    pub clients: Vec<String>,
    pub connections: Vec<McpConnectionRow>,
    /// Whether the bridge executable exists; a development build may not have built it.
    pub bridge_found: bool,
    /// What to run in a terminal to register the server in Claude Code.
    pub claude_code_command: String,
    /// Whether Claude Code has Oxbow registered and still pointing at this app's bridge.
    pub claude_code: Registration,
    /// The other accounts of Claude Code, Codex and Gemini CLI Oxbow was added to, in the order they were added.
    pub account_folders: Vec<AccountFolderStatus>,
    /// The same for every other app, in `McpApp::ALL` order.
    pub apps: Vec<AppRegistration>,
}

/// Another account of `client`, kept in the folder its variable points at.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountFolderStatus {
    pub client: AccountClient,
    pub folder: String,
    /// What to run in a terminal to register the server in that account; only Claude Code's, whose CLI does
    /// it. Oxbow edits the other clients' files itself.
    pub command: Option<String>,
    pub registration: Registration,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppRegistration {
    pub app: McpApp,
    pub registration: Registration,
}

pub fn activity_listener<R: Runtime>(app: AppHandle<R>) -> ActivityListener {
    std::sync::Arc::new(move |entry| {
        if let Err(error) = app.emit(MCP_ACTIVITY_EVENT, entry) {
            log::error!("could not send MCP activity to the window: {error}");
        }
    })
}

/// Sends each accepted `propose_changes` to the window, which opens the table's tab with the changes pending.
pub fn proposal_listener<R: Runtime>(app: AppHandle<R>) -> ProposalListener {
    std::sync::Arc::new(move |proposal| {
        if let Err(error) = app.emit(MCP_CHANGE_PROPOSAL_EVENT, proposal) {
            log::error!("could not send proposed changes to the window: {error}");
        }
    })
}

/// Sends each accepted `open_query` to the window, which opens the SQL in a new editor tab.
pub fn draft_listener<R: Runtime>(app: AppHandle<R>) -> QueryDraftListener {
    std::sync::Arc::new(move |draft| {
        if let Err(error) = app.emit(MCP_QUERY_DRAFT_EVENT, draft) {
            log::error!("could not send an agent's SQL to the window: {error}");
        }
    })
}

/// Sends each tool call's start and end to the window, for the status bar's live indicator.
pub fn call_listener<R: Runtime>(app: AppHandle<R>) -> CallListener {
    std::sync::Arc::new(move |event| {
        if let Err(error) = app.emit(MCP_CALL_EVENT, event) {
            log::error!("could not send an MCP call to the window: {error}");
        }
    })
}

pub fn clients_listener<R: Runtime>(app: AppHandle<R>) -> ClientsListener {
    std::sync::Arc::new(move |clients| {
        if let Err(error) = app.emit(MCP_CLIENTS_EVENT, &clients) {
            log::error!("could not send the MCP clients to the window: {error}");
        }
    })
}

#[tauri::command]
pub fn mcp_status(
    state: State<'_, AppState>,
    mcp: State<'_, McpHost>,
) -> Result<McpStatus, CommandError> {
    status(&state, &mcp)
}

#[tauri::command]
pub fn set_mcp_enabled(
    state: State<'_, AppState>,
    mcp: State<'_, McpHost>,
    enabled: bool,
) -> Result<McpStatus, CommandError> {
    mcp.server
        .service()
        .access()
        .set_enabled(enabled)
        .map_err(settings_failure)?;
    status(&state, &mcp)
}

#[tauri::command]
pub fn set_mcp_connection_access(
    state: State<'_, AppState>,
    mcp: State<'_, McpHost>,
    connection_id: String,
    access: ConnectionAccess,
) -> Result<McpStatus, CommandError> {
    mcp.server
        .service()
        .access()
        .set_access(&connection_id, access)
        .map_err(settings_failure)?;
    status(&state, &mcp)
}

/// Makes the MCP log in to `connection_id` as `user` with `password` (empty: none) instead of the
/// connection's own user. The password goes to the Keychain; an open MCP session on it is closed.
#[tauri::command]
pub async fn set_mcp_connection_user(
    state: State<'_, AppState>,
    mcp: State<'_, McpHost>,
    connection_id: String,
    user: String,
    password: String,
) -> Result<McpStatus, CommandError> {
    let saved = state
        .connections()
        .get(&connection_id)
        .map_err(crate::connections::ConnectionServiceError::from)?;
    if saved.is_none() {
        return Err(CommandFailure::ConnectionNotFound { connection_id }.into());
    }
    mcp.server
        .service()
        .set_user(&connection_id, user, password)
        .await
        .map_err(settings_failure)?;
    status(&state, &mcp)
}

/// Makes the MCP log in to `connection_id` as the connection's own user again, deleting the separate user's
/// password from the Keychain.
#[tauri::command]
pub async fn clear_mcp_connection_user(
    state: State<'_, AppState>,
    mcp: State<'_, McpHost>,
    connection_id: String,
) -> Result<McpStatus, CommandError> {
    mcp.server
        .service()
        .clear_user(&connection_id)
        .await
        .map_err(settings_failure)?;
    status(&state, &mcp)
}

/// Protects `connection_id` from agents' writes or not. Protecting it turns Read & Write into Read Only.
#[tauri::command]
pub fn set_mcp_connection_protected(
    state: State<'_, AppState>,
    mcp: State<'_, McpHost>,
    connection_id: String,
    protected: bool,
) -> Result<McpStatus, CommandError> {
    mcp.server
        .service()
        .access()
        .set_protected(&connection_id, protected)
        .map_err(settings_failure)?;
    status(&state, &mcp)
}

/// The statements that would create a read-only login named `user` on `connection_id`, password hidden.
#[tauri::command]
pub async fn preview_mcp_read_only_user(
    mcp: State<'_, McpHost>,
    connection_id: String,
    user: String,
) -> Result<Vec<String>, CommandError> {
    mcp.server
        .service()
        .preview_read_only_user(&connection_id, &user)
        .await
        .map_err(create_user_failure)
}

/// Creates a login named `user` on `connection_id` that can only read, with the connection's own login and a
/// generated password, and makes it the connection's MCP user.
#[tauri::command]
pub async fn create_mcp_read_only_user(
    state: State<'_, AppState>,
    mcp: State<'_, McpHost>,
    connection_id: String,
    user: String,
) -> Result<McpStatus, CommandError> {
    mcp.server
        .service()
        .create_read_only_user(&connection_id, &user)
        .await
        .map_err(create_user_failure)?;
    status(&state, &mcp)
}

/// What the login agents use on `connection_id` may do, read on the MCP's own session; `None` for an engine
/// without logins.
#[tauri::command]
pub async fn check_mcp_login(
    mcp: State<'_, McpHost>,
    connection_id: String,
) -> Result<Option<LoginPrivileges>, CommandError> {
    Ok(mcp
        .server
        .service()
        .login_privileges(&connection_id)
        .await?)
}

/// Replaces the tables and columns hidden from agents on `connection_id`; empty lists hide nothing. Applies
/// from the next tool call.
#[tauri::command]
pub fn set_mcp_hidden(
    state: State<'_, AppState>,
    mcp: State<'_, McpHost>,
    connection_id: String,
    hidden: HiddenObjects,
) -> Result<McpStatus, CommandError> {
    mcp.server
        .service()
        .access()
        .set_hidden(&connection_id, hidden)
        .map_err(settings_failure)?;
    status(&state, &mcp)
}

/// The latest tool calls, newest first; only those of `connection_id` when given.
#[tauri::command]
pub fn list_mcp_activity(
    mcp: State<'_, McpHost>,
    connection_id: Option<String>,
) -> Result<Vec<ActivityEntry>, CommandError> {
    mcp.server
        .service()
        .activity()
        .recent(ACTIVITY_LIMIT, connection_id.as_deref())
        .map_err(settings_failure)
}

/// Stops the agent's statement behind call `key` on the server, if it still runs; the agent gets the call's
/// error as if it had cancelled it itself.
#[tauri::command]
pub async fn cancel_mcp_call(mcp: State<'_, McpHost>, key: String) -> Result<(), CommandError> {
    mcp.server.service().cancel(&key).await;
    Ok(())
}

/// Clears the tool calls on `connection_id`, or all of them when it is `None`.
#[tauri::command]
pub fn clear_mcp_activity(
    mcp: State<'_, McpHost>,
    connection_id: Option<String>,
) -> Result<(), CommandError> {
    mcp.server
        .service()
        .activity()
        .clear(connection_id.as_deref())
        .map_err(settings_failure)
}

/// Shows the activity log file in the file manager (Finder on macOS); nothing to show before the first call.
#[tauri::command]
pub fn reveal_mcp_activity_log<R: Runtime>(
    app: AppHandle<R>,
    mcp: State<'_, McpHost>,
) -> Result<(), CommandError> {
    use tauri_plugin_opener::OpenerExt as _;
    let path = mcp.server.service().activity().path().to_path_buf();
    let target = if path.exists() {
        path
    } else {
        path.parent().map(Path::to_path_buf).unwrap_or(path)
    };
    app.opener()
        .reveal_item_in_dir(target)
        .map_err(settings_failure)
}

/// Registers the bridge in Claude Code's user configuration: the default account's, or the one in `folder`,
/// which Settings then lists among the accounts.
#[tauri::command]
pub async fn add_mcp_to_claude_code(
    folder: Option<PathBuf>,
    mcp: State<'_, McpHost>,
) -> Result<(), CommandError> {
    if let Some(folder) = &folder {
        check_account_folder(AccountClient::ClaudeCode, folder, |message| {
            CommandFailure::ClaudeCodeFailed { message }.into()
        })?;
    }
    let (bridge, socket) = (mcp.bridge.clone(), mcp.socket.clone());
    let target = folder.clone();
    tauri::async_runtime::spawn_blocking(move || {
        add_to_claude_code(&bridge, &socket, target.as_deref())
    })
    .await
    .map_err(|error| CommandFailure::ClaudeCodeFailed {
        message: error.to_string(),
    })?
    .map_err(claude_code_failure)?;
    let Some(folder) = folder else {
        return Ok(());
    };
    list_account(&mcp, AccountClient::ClaudeCode, folder)
}

/// A folder Settings can add as another account of `client`: a folder that exists, and not the default
/// account's own, which the client's main row already covers. Blocking for Codex the first time (`$CODEX_HOME`).
/// `failed` makes the client's own error for a path that is not a folder.
fn check_account_folder(
    client: AccountClient,
    folder: &Path,
    failed: impl FnOnce(String) -> CommandError,
) -> Result<(), CommandError> {
    if !folder.is_absolute() || !folder.is_dir() {
        return Err(failed(format!("{} is not a folder", folder.display())));
    }
    if client
        .default_folder()
        .is_some_and(|default| default == folder)
    {
        return Err(CommandFailure::DefaultAccountFolder { client }.into());
    }
    Ok(())
}

fn list_account(mcp: &McpHost, client: AccountClient, folder: PathBuf) -> Result<(), CommandError> {
    mcp.server
        .service()
        .access()
        .add_account_folder(&AccountFolder { client, folder })
        .map(|_| ())
        .map_err(settings_failure)
}

fn forget_account(
    mcp: &McpHost,
    client: AccountClient,
    folder: PathBuf,
) -> Result<(), CommandError> {
    mcp.server
        .service()
        .access()
        .remove_account_folder(&AccountFolder { client, folder })
        .map(|_| ())
        .map_err(settings_failure)
}

fn claude_code_failure(error: InstallError) -> CommandError {
    match error {
        InstallError::ClaudeNotFound { command } => {
            CommandFailure::ClaudeCodeNotFound { command }.into()
        }
        InstallError::Failed(message) => CommandFailure::ClaudeCodeFailed { message }.into(),
    }
}

/// Registers the bridge in `app`'s config file. Some apps read it only at start: the pane says so.
#[tauri::command]
pub async fn add_mcp_to_app(
    app: McpApp,
    folder: Option<PathBuf>,
    mcp: State<'_, McpHost>,
) -> Result<(), CommandError> {
    let failed =
        move |message: String| CommandError::from(CommandFailure::McpAppFailed { app, message });
    let account = folder.map(|folder| account_of(app, folder)).transpose()?;
    let (bridge, socket) = (mcp.bridge.clone(), mcp.socket.clone());
    let target = account.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(account) = &target {
            check_account_folder(account.client, &account.folder, failed)?;
        }
        let config = app_config(app, target.as_ref())?;
        app.add(&config, &bridge, &socket)
            .map_err(|error| failed(error.to_string()))
    })
    .await
    .map_err(|error| failed(error.to_string()))??;
    let Some(AccountFolder { client, folder }) = account else {
        return Ok(());
    };
    list_account(&mcp, client, folder)
}

/// The account of `app` kept in `folder`; refused for an app that has a single config file.
fn account_of(app: McpApp, folder: PathBuf) -> Result<AccountFolder, CommandError> {
    let Some(client) = AccountClient::of_app(app) else {
        return Err(CommandFailure::McpAppFailed {
            app,
            message: "it has no other accounts".into(),
        }
        .into());
    };
    Ok(AccountFolder { client, folder })
}

/// `app`'s config file: the main one, or the one of `account`. Blocking for Codex the first time.
fn app_config(app: McpApp, account: Option<&AccountFolder>) -> Result<PathBuf, CommandError> {
    if let Some(account) = account {
        return Ok(account.client.config_in(&account.folder));
    }
    app.config_path().ok_or_else(|| {
        CommandFailure::McpAppFailed {
            app,
            message: "could not find your home folder".into(),
        }
        .into()
    })
}

/// Takes Oxbow out of Claude Code's user configuration (`claude mcp remove`): the default account's, or the
/// one in `folder`, which Settings then stops listing. An account that no longer has Oxbow (its folder may be
/// gone) is only forgotten, without running the CLI.
#[tauri::command]
pub async fn remove_mcp_from_claude_code(
    folder: Option<PathBuf>,
    mcp: State<'_, McpHost>,
) -> Result<(), CommandError> {
    let registered = registration(
        claude_code_config_path(folder.as_deref()),
        &mcp,
        claude_code_registration,
    ) != Registration::NotRegistered;
    if registered || folder.is_none() {
        let target = folder.clone();
        tauri::async_runtime::spawn_blocking(move || remove_from_claude_code(target.as_deref()))
            .await
            .map_err(|error| CommandFailure::ClaudeCodeFailed {
                message: error.to_string(),
            })?
            .map_err(claude_code_failure)?;
    }
    let Some(folder) = folder else {
        return Ok(());
    };
    forget_account(&mcp, AccountClient::ClaudeCode, folder)
}

/// Takes Oxbow out of `app`'s config file, leaving the rest of it: the main one, or the one of the account kept
/// in `folder`, which Settings then stops listing. An account that no longer has Oxbow (its folder may be gone)
/// is only forgotten. Some apps notice only when they start.
#[tauri::command]
pub async fn remove_mcp_from_app(
    app: McpApp,
    folder: Option<PathBuf>,
    mcp: State<'_, McpHost>,
) -> Result<(), CommandError> {
    let failed =
        move |message: String| CommandError::from(CommandFailure::McpAppFailed { app, message });
    let account = folder.map(|folder| account_of(app, folder)).transpose()?;
    let (bridge, socket) = (mcp.bridge.clone(), mcp.socket.clone());
    let target = account.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let config = app_config(app, target.as_ref())?;
        let registered = app.registration(&config, &bridge, &socket) != Registration::NotRegistered;
        if target.is_some() && !registered {
            return Ok(());
        }
        app.remove(&config)
            .map_err(|error| failed(error.to_string()))
    })
    .await
    .map_err(|error| failed(error.to_string()))??;
    let Some(AccountFolder { client, folder }) = account else {
        return Ok(());
    };
    forget_account(&mcp, client, folder)
}

fn status(state: &AppState, mcp: &McpHost) -> Result<McpStatus, CommandError> {
    let settings = mcp.server.service().access().settings();
    let own = own_addresses();
    let connections = state
        .connections()
        .list()
        .map_err(crate::connections::ConnectionServiceError::from)?
        .into_iter()
        .map(|config| McpConnectionRow {
            local: config.host.is_empty()
                || (config.ssh.is_none() && is_local_host(&config.host, &own)),
            access: settings.access(&config.id),
            mcp_user: settings.user(&config.id).map(|user| user.user.clone()),
            hidden: settings.hidden(&config.id),
            protected: settings.is_protected(&config.id),
            id: config.id,
            name: config.name,
            engine: config.engine,
        })
        .collect();
    Ok(McpStatus {
        enabled: settings.enabled,
        clients: mcp.server.clients(),
        connections,
        bridge_found: mcp.bridge.is_file(),
        claude_code_command: claude_code_command(&mcp.bridge, &mcp.socket, None),
        claude_code: registration(claude_code_config_path(None), mcp, claude_code_registration),
        account_folders: settings
            .account_folders
            .iter()
            .map(|account| account_status(account, mcp))
            .collect(),
        apps: McpApp::ALL
            .into_iter()
            .map(|app| AppRegistration {
                app,
                registration: registration(app.config_path(), mcp, |config, bridge, socket| {
                    app.registration(config, bridge, socket)
                }),
            })
            .collect(),
    })
}

fn account_status(account: &AccountFolder, mcp: &McpHost) -> AccountFolderStatus {
    let AccountFolder { client, folder } = account;
    let config = client.config_in(folder);
    let (command, registration) = match AccountClient::app(*client) {
        None => (
            Some(claude_code_command(&mcp.bridge, &mcp.socket, Some(folder))),
            claude_code_registration(&config, &mcp.bridge, &mcp.socket),
        ),
        Some(app) => (None, app.registration(&config, &mcp.bridge, &mcp.socket)),
    };
    AccountFolderStatus {
        client: *client,
        folder: folder.display().to_string(),
        command,
        registration,
    }
}

fn registration(
    config: Option<std::path::PathBuf>,
    mcp: &McpHost,
    read: impl Fn(&std::path::Path, &std::path::Path, &std::path::Path) -> Registration,
) -> Registration {
    config.map_or(Registration::NotRegistered, |config| {
        read(&config, &mcp.bridge, &mcp.socket)
    })
}

/// Database and session errors keep their kinds, so the window explains them like any other; the rest are
/// settings failures with their message.
fn create_user_failure(error: CreateUserError) -> CommandError {
    match error {
        CreateUserError::Session(error) => error.into(),
        CreateUserError::Driver(error) => error.into(),
        CreateUserError::NotFound(connection_id) => {
            CommandFailure::ConnectionNotFound { connection_id }.into()
        }
        other => settings_failure(other),
    }
}

fn settings_failure(error: impl std::fmt::Display) -> CommandError {
    CommandFailure::McpSettings {
        message: error.to_string(),
    }
    .into()
}

/// The addresses assigned to this machine's network interfaces. Empty when they cannot be read, which leaves
/// only the loopback and `localhost` rules.
fn own_addresses() -> Vec<IpAddr> {
    if_addrs::get_if_addrs()
        .map(|interfaces| interfaces.iter().map(if_addrs::Interface::ip).collect())
        .unwrap_or_default()
}

/// Whether a database at `host` runs on this machine, so an agent reads local data: `localhost` and
/// `*.localhost`, the whole loopback range, or an address in `own_addresses`. A host name that is not one of
/// those is remote, even if it resolves to this machine.
fn is_local_host(host: &str, own_addresses: &[IpAddr]) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    let literal = host.trim_start_matches('[').trim_end_matches(']');
    match literal.parse::<IpAddr>() {
        Ok(ip) => ip.to_canonical().is_loopback() || own_addresses.contains(&ip),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own() -> Vec<IpAddr> {
        vec!["192.168.1.20".parse().unwrap(), "fe80::1".parse().unwrap()]
    }

    #[test]
    fn localhost_names_are_local() {
        for host in ["localhost", "LOCALHOST", "db.localhost", "localhost."] {
            assert!(is_local_host(host, &[]), "{host}");
        }
        assert!(!is_local_host("notlocalhost", &[]));
        assert!(!is_local_host("localhost.example.com", &[]));
    }

    #[test]
    fn the_whole_loopback_range_is_local() {
        for host in [
            "127.0.0.1",
            "127.1.2.3",
            "127.255.255.254",
            "::1",
            "[::1]",
            "::ffff:127.0.0.1",
        ] {
            assert!(is_local_host(host, &[]), "{host}");
        }
        assert!(!is_local_host("128.0.0.1", &[]));
    }

    #[test]
    fn an_address_of_this_machine_is_local() {
        assert!(is_local_host("192.168.1.20", &own()));
        assert!(is_local_host("fe80::1", &own()));
    }

    #[test]
    fn other_machines_stay_remote() {
        for host in ["192.168.1.21", "db.example.com", "10.0.0.5", "", "0.0.0.0"] {
            assert!(!is_local_host(host, &own()), "{host}");
        }
    }
}
