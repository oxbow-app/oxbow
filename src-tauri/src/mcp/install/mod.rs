//! Registering the bridge with MCP clients, always in the user's own client configuration and never in a
//! repo: Claude Code through its CLI (`claude_code.rs`), the other apps by editing their config file
//! (`McpApp`: a JSON `mcpServers` object, or Codex's TOML). Claude Code, Codex and Gemini CLI can also keep
//! other accounts in folders of their own (`AccountClient`).

mod account_client;
mod app;
mod claude_code;
mod codex;
mod json_config;
mod login_env;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

pub use account_client::AccountClient;
pub use app::McpApp;
pub use claude_code::{
    add_to_claude_code, claude_code_command, claude_code_config_path, claude_code_registration,
    remove_from_claude_code,
};
pub use codex::prefetch_codex_home;

/// The name the server has in clients that only use it in commands and tool names (Claude Code, Codex).
const SERVER_NAME: &str = "oxbow";

/// The name the server has in clients that show their config key as its name (Claude Desktop, Cursor, ...).
const DISPLAY_SERVER_NAME: &str = "Oxbow";

/// Why the bridge could not be registered.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// `command` is the line to run by hand.
    #[error("Claude Code was not found")]
    ClaudeNotFound { command: String },
    #[error("{0}")]
    Failed(String),
}

/// Whether a client has Oxbow registered, and whether the registration still points at this app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Registration {
    NotRegistered,
    Registered,
    /// Registered, but the bridge it launches is not the current one (the app moved) or does not exist.
    OutOfDate,
}

/// The arguments the client passes to the bridge.
fn bridge_arguments(socket: &Path) -> Vec<String> {
    vec!["--socket".into(), socket.display().to_string()]
}

/// Whether a registered `command` and `args` launch this bridge with this socket.
fn registration_of(
    command: Option<&str>,
    args: Option<Vec<String>>,
    bridge: &Path,
    socket: &Path,
) -> Registration {
    let current = command == Some(bridge.display().to_string().as_str())
        && args == Some(bridge_arguments(socket))
        && bridge.is_file();
    if current {
        Registration::Registered
    } else {
        Registration::OutOfDate
    }
}

/// The user's home: `$HOME` on macOS and Linux, the profile folder (`%USERPROFILE%`) on Windows.
fn home() -> Option<PathBuf> {
    std::env::home_dir().filter(|home| !home.as_os_str().is_empty())
}

/// The text of `config`, or `None` when the file does not exist yet.
fn read_existing(config: &Path) -> Result<Option<String>, InstallError> {
    match retry_while_in_use(|| std::fs::read_to_string(config)) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_failure("read", config, &error)),
    }
}

/// Writes `text` to `config`, creating its folder. A file that `existed` is copied to `<name>.bak` first and
/// replaced atomically.
fn save_config(config: &Path, existed: bool, text: &str) -> Result<(), InstallError> {
    let folder = config
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder)
        .map_err(|error| io_failure("create the folder of", config, &error))?;
    if existed {
        let mut backup = config.as_os_str().to_owned();
        backup.push(".bak");
        let backup = PathBuf::from(backup);
        retry_while_in_use(|| std::fs::copy(config, &backup))
            .map_err(|error| io_failure("back up", config, &error))?;
    }
    retry_while_in_use(|| write_atomically(folder, config, text))
        .map_err(|error| io_failure("write", config, &error))
}

/// How long to wait before each new try at a file another app has open.
const IN_USE_RETRY_DELAYS: [Duration; 4] = [
    Duration::from_millis(50),
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(400),
];

/// Runs `operation`, trying again a few times while another app has the file open. On Windows an app that is
/// rewriting its config (Claude Desktop does several times as it starts) locks it for a moment.
fn retry_while_in_use<T>(operation: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    retry_with_delays(&IN_USE_RETRY_DELAYS, operation)
}

fn retry_with_delays<T>(
    delays: &[Duration],
    mut operation: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    let mut delays = delays.iter();
    loop {
        match operation() {
            Err(error) if is_in_use(&error) => match delays.next() {
                Some(delay) => std::thread::sleep(*delay),
                None => return Err(error),
            },
            result => return result,
        }
    }
}

/// Whether `error` means another process has the file open: access denied (a rename over a file being
/// written), a sharing violation or a lock violation.
#[cfg(windows)]
fn is_in_use(error: &std::io::Error) -> bool {
    matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// Only Windows locks files that another process has open.
#[cfg(not(windows))]
fn is_in_use(_error: &std::io::Error) -> bool {
    false
}

/// Writes `text` to a temp file in `folder` and renames it over `destination`, so a crash never leaves a
/// half-written config. The file keeps the permissions of the one it replaces.
fn write_atomically(folder: &Path, destination: &Path, text: &str) -> std::io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(folder)?;
    temp.write_all(text.as_bytes())?;
    if let Ok(metadata) = std::fs::metadata(destination) {
        std::fs::set_permissions(temp.path(), metadata.permissions())?;
    }
    temp.as_file().sync_all()?;
    temp.persist(destination).map_err(|error| error.error)?;
    Ok(())
}

fn io_failure(action: &str, path: &Path, error: &std::io::Error) -> InstallError {
    InstallError::Failed(format!("could not {action} {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_errors_are_not_retried() {
        let mut tries = 0;
        let result: std::io::Result<()> = retry_with_delays(&IN_USE_RETRY_DELAYS, || {
            tries += 1;
            Err(std::io::ErrorKind::NotFound.into())
        });
        assert!(result.is_err());
        assert_eq!(tries, 1);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_in_use_is_tried_again_until_it_is_free_or_the_delays_run_out() {
        let delays = [Duration::ZERO; 2];
        let sharing_violation = || std::io::Error::from_raw_os_error(32);
        let mut tries = 0;
        let freed = retry_with_delays(&delays, || {
            tries += 1;
            if tries < 3 {
                Err(sharing_violation())
            } else {
                Ok(tries)
            }
        });
        assert_eq!(freed.unwrap(), 3);
        tries = 0;
        let still_in_use: std::io::Result<()> = retry_with_delays(&delays, || {
            tries += 1;
            Err(sharing_violation())
        });
        assert_eq!(still_in_use.unwrap_err().raw_os_error(), Some(32));
        assert_eq!(tries, 3);
    }
}

#[cfg(test)]
mod testing {
    use std::path::{Path, PathBuf};

    /// An empty file standing in for the bridge executable, so registrations can read as current.
    pub fn bridge(dir: &Path) -> PathBuf {
        let bridge = dir.join("oxbow-mcp");
        std::fs::write(&bridge, "").unwrap();
        bridge
    }
}
