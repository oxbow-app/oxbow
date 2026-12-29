//! Oxbow's MCP server: agents (Claude Code, Claude Desktop) read the schema of, run read-only queries on, and,
//! where the user allows it, change rows of or propose changes for review on the connections the user shares.
//!
//! Clients launch the `oxbow-mcp` bridge (`src/bin/oxbow-mcp.rs`) as a stdio server; the bridge forwards each
//! line to the endpoint this app listens on (a Unix socket, or a named pipe on Windows). The app does the work,
//! so passwords stay in its process and its credential store, and Settings sees the activity live.

mod access;
mod activity;
#[cfg(target_os = "linux")]
pub mod appimage_bridge;
mod calls;
pub mod commands;
mod endpoint;
mod format;
mod hidden;
mod hidden_query;
mod install;
#[cfg(unix)]
pub mod new_session;
mod open_query;
mod propose_changes;
mod protocol;
mod read_only_user;
mod read_query;
mod server;
mod service;
mod write_statement;

pub use access::{
    AccessStore, AccessStoreError, AccountFolder, ChangesAccess, ConnectionAccess, McpSettings,
    McpUser, QueryAccess,
};
pub use activity::{ActivityEntry, ActivityListener, ActivityLog, ActivityResult};
pub use calls::{CallEvent, CallListener, CallStarted};
pub use hidden::{HiddenColumn, HiddenObjects, HiddenTable};
pub use install::{
    AccountClient, InstallError, McpApp, Registration, add_to_claude_code, claude_code_command,
    claude_code_config_path, claude_code_registration, prefetch_codex_home,
    remove_from_claude_code,
};
pub use open_query::{QueryDraft, QueryDraftListener, ScriptSummary};
pub use propose_changes::{ChangeProposal, MAX_CHANGES, ProposalListener};
pub use read_query::{ReadOutput, run_read_only};
pub use server::{ClientsListener, McpServer};
pub use service::{CreateUserError, McpService, ToolOutcome};
pub use write_statement::run_row_change;

/// Name of the sharing settings file, inside the app config dir.
pub const SETTINGS_FILE: &str = "mcp.json";
/// Name of the activity log (JSON lines), inside the app data dir.
pub const ACTIVITY_FILE: &str = "mcp-activity.jsonl";
/// File name of the bridge executable, next to the app's own (`oxbow-mcp.exe` on Windows).
pub const BRIDGE_NAME: &str = "oxbow-mcp";

pub use endpoint::address as bridge_address;
#[cfg(windows)]
pub use endpoint::check_server as check_pipe_server;

/// The running server and where its pieces are, managed by Tauri for the Settings commands.
pub struct McpHost {
    pub server: std::sync::Arc<McpServer>,
    /// Where the bridge connects: the socket's path, or the pipe's name on Windows. Passed as `--socket`.
    pub socket: std::path::PathBuf,
    /// The bridge executable clients launch; it may be missing in a development build that did not build it.
    pub bridge: std::path::PathBuf,
}
