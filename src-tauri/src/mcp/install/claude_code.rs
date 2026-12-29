//! Claude Code: registered with its own CLI (`claude mcp add`), which owns `~/.claude.json`. Oxbow only reads
//! that file, to tell whether the registration is current.
//!
//! A second Claude Code account lives in another folder, which the CLI uses when `CLAUDE_CONFIG_DIR` points at
//! it, and keeps its servers in `.claude.json` there. Every function takes that `folder`; `None` is the default
//! account, for which the variable is cleared rather than set to `~/.claude`, since the CLI reads a different
//! login when the variable names the default folder.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::{InstallError, Registration, SERVER_NAME, bridge_arguments, home, json_config};

/// The arguments after `claude`, for the user scope so every project sees the server.
fn add_arguments(bridge: &Path, socket: &Path) -> Vec<String> {
    let mut words = vec![
        "mcp".into(),
        "add".into(),
        "--scope".into(),
        "user".into(),
        SERVER_NAME.into(),
        "--".into(),
        bridge.display().to_string(),
    ];
    words.extend(bridge_arguments(socket));
    words
}

/// The arguments after `claude` that take Oxbow out of the user scope.
const REMOVE_ARGUMENTS: [&str; 5] = ["mcp", "remove", "--scope", "user", SERVER_NAME];

/// The command a user can paste in a terminal to register the server, with paths quoted for the shell.
pub fn claude_code_command(bridge: &Path, socket: &Path, folder: Option<&Path>) -> String {
    command_line(folder, &add_arguments(bridge, socket))
}

/// `claude` and `arguments` as one line for a terminal, run against `folder` when one is given.
fn command_line(folder: Option<&Path>, arguments: &[String]) -> String {
    let words: Vec<String> = std::iter::once("claude".to_owned())
        .chain(arguments.iter().map(|word| shell_quote(word)))
        .collect();
    let command = words.join(" ");
    match folder {
        Some(folder) => with_config_dir(&folder.display().to_string(), &command),
        None => command,
    }
}

/// `command` run with `CLAUDE_CONFIG_DIR` set to `folder`, for the line only: a POSIX shell takes the variable
/// before the command. `command claude` skips a shell function named `claude`, which people who keep two
/// accounts often write to clear that very variable.
#[cfg(not(windows))]
fn with_config_dir(folder: &str, command: &str) -> String {
    format!(
        "{CONFIG_DIR_VARIABLE}={} command {command}",
        shell_quote(folder)
    )
}

/// The same in PowerShell, the shell Windows Terminal opens, where the variable stays set in that window. The
/// value is always quoted: PowerShell reads a bare path as a command.
#[cfg(windows)]
fn with_config_dir(folder: &str, command: &str) -> String {
    format!("$env:{CONFIG_DIR_VARIABLE} = \"{folder}\"; {command}")
}

/// Runs `claude mcp add` against `folder`, replacing an earlier `oxbow` entry so a moved app gets its new path.
/// Blocking.
pub fn add_to_claude_code(
    bridge: &Path,
    socket: &Path,
    folder: Option<&Path>,
) -> Result<(), InstallError> {
    let Some(claude) = find_claude() else {
        return Err(InstallError::ClaudeNotFound {
            command: claude_code_command(bridge, socket, folder),
        });
    };
    // Missing is fine: there may be nothing to replace.
    let _ = claude_command(&claude, folder)
        .args(REMOVE_ARGUMENTS)
        .output();
    let output = claude_command(&claude, folder)
        .args(add_arguments(bridge, socket))
        .output()
        .map_err(|error| InstallError::Failed(format!("could not run Claude Code: {error}")))?;
    if output.status.success() {
        return Ok(());
    }
    let mut message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if message.is_empty() {
        message = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    }
    Err(InstallError::Failed(message))
}

/// The `claude mcp remove` line a user can paste in a terminal.
fn claude_code_remove_command(folder: Option<&Path>) -> String {
    let arguments = REMOVE_ARGUMENTS.map(str::to_owned);
    command_line(folder, &arguments)
}

/// Runs `claude mcp remove` against `folder`, so new Claude Code sessions no longer see Oxbow. Blocking.
pub fn remove_from_claude_code(folder: Option<&Path>) -> Result<(), InstallError> {
    let Some(claude) = find_claude() else {
        return Err(InstallError::ClaudeNotFound {
            command: claude_code_remove_command(folder),
        });
    };
    let output = claude_command(&claude, folder)
        .args(REMOVE_ARGUMENTS)
        .output()
        .map_err(|error| InstallError::Failed(format!("could not run Claude Code: {error}")))?;
    if output.status.success() {
        return Ok(());
    }
    let mut message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if message.is_empty() {
        message = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    }
    Err(InstallError::Failed(message))
}

/// `claude` as a command for the account in `folder`, started without a console window on Windows: a console
/// program run from a window app opens one for itself, which would flash on screen. The default account clears
/// a `CLAUDE_CONFIG_DIR` Oxbow may have inherited (from a terminal it was started in), so it always writes the
/// file `claude_code_config_path(None)` reads.
fn claude_command(claude: &Path, folder: Option<&Path>) -> Command {
    let mut command = Command::new(claude);
    match folder {
        Some(folder) => command.env(CONFIG_DIR_VARIABLE, folder),
        None => command.env_remove(CONFIG_DIR_VARIABLE),
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// The variable that points Claude Code at another account's folder.
const CONFIG_DIR_VARIABLE: &str = "CLAUDE_CONFIG_DIR";

/// The name of Claude Code's user configuration file, in the home folder or in an account's folder.
pub(super) const CONFIG_FILE: &str = ".claude.json";

/// Claude Code's user configuration file for the account in `folder`, where `claude mcp add --scope user`
/// writes: `~/.claude.json` for the default one.
pub fn claude_code_config_path(folder: Option<&Path>) -> Option<PathBuf> {
    match folder {
        Some(folder) => Some(folder.join(CONFIG_FILE)),
        None => home().map(|home| home.join(CONFIG_FILE)),
    }
}

/// The default account's own folder, `~/.claude`. It is not another account: with the variable pointing at it,
/// Claude Code reads a different login, so it cannot be added as one.
pub fn claude_code_default_folder() -> Option<PathBuf> {
    home().map(|home| home.join(".claude"))
}

/// Whether Claude Code's user configuration registers this bridge, read-only.
pub fn claude_code_registration(config: &Path, bridge: &Path, socket: &Path) -> Registration {
    json_config::registration(config, SERVER_NAME, bridge, socket)
}

/// `claude` on the `PATH`, or where its installers put it: an app opened from the Finder gets a minimal
/// `PATH` that has none of them.
fn find_claude() -> Option<PathBuf> {
    let from_path = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .unwrap_or_default();
    from_path
        .into_iter()
        .chain(installer_dirs(home()))
        .flat_map(|dir| CLAUDE_FILES.map(|file| dir.join(file)))
        .find(|candidate| candidate.is_file())
}

/// The CLI's file names: its native installer puts `claude.exe` on Windows and npm a `claude.cmd` script.
#[cfg(windows)]
const CLAUDE_FILES: [&str; 2] = ["claude.exe", "claude.cmd"];
#[cfg(not(windows))]
const CLAUDE_FILES: [&str; 1] = ["claude"];

/// Where Claude Code's installers put the CLI: the native installer's `~/.local/bin` everywhere, the older
/// local install, Homebrew, and npm's global folder on Windows.
fn installer_dirs(home: Option<PathBuf>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = home
        .iter()
        .flat_map(|home| {
            [
                home.join(".local").join("bin"),
                home.join(".claude").join("local"),
            ]
        })
        .collect();
    if cfg!(windows) {
        dirs.extend(std::env::var_os("APPDATA").map(|appdata| PathBuf::from(appdata).join("npm")));
    } else {
        dirs.extend([
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ]);
    }
    dirs
}

/// Quotes `word` for a POSIX shell when it needs it (Terminal on macOS, a Linux terminal).
#[cfg(not(windows))]
fn shell_quote(word: &str) -> String {
    if word
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./=:@".contains(c))
    {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// Quotes `word` in double quotes when it needs it, which PowerShell and the Command Prompt both read. Windows
/// paths cannot hold a double quote, so there is nothing to escape inside.
#[cfg(windows)]
fn shell_quote(word: &str) -> String {
    if word
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./\\=:@".contains(c))
    {
        return word.to_owned();
    }
    format!("\"{word}\"")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::testing::bridge;
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn the_command_quotes_paths_with_spaces() {
        let command = claude_code_command(
            Path::new("/Applications/Oxbow.app/Contents/MacOS/oxbow-mcp"),
            Path::new("/Users/me/Library/Application Support/dev.oxbow.desktop/mcp.sock"),
            None,
        );
        assert_eq!(
            command,
            "claude mcp add --scope user oxbow -- /Applications/Oxbow.app/Contents/MacOS/oxbow-mcp \
             --socket '/Users/me/Library/Application Support/dev.oxbow.desktop/mcp.sock'"
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn the_command_for_another_account_sets_its_folder_for_that_line() {
        let command = claude_code_command(
            Path::new("/x/oxbow-mcp"),
            Path::new("/y/mcp.sock"),
            Some(Path::new("/Users/me/Claude Work")),
        );
        assert_eq!(
            command,
            "CLAUDE_CONFIG_DIR='/Users/me/Claude Work' command claude mcp add --scope user oxbow -- /x/oxbow-mcp \
             --socket /y/mcp.sock"
        );
        assert_eq!(
            claude_code_remove_command(Some(Path::new("/Users/me/.claude-work"))),
            "CLAUDE_CONFIG_DIR=/Users/me/.claude-work command claude mcp remove --scope user oxbow"
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_command_for_another_account_sets_its_folder_in_powershell() {
        let command = claude_code_remove_command(Some(Path::new(r"C:\Users\me\.claude-work")));
        assert_eq!(
            command,
            r#"$env:CLAUDE_CONFIG_DIR = "C:\Users\me\.claude-work"; claude mcp remove --scope user oxbow"#
        );
    }

    #[test]
    fn another_account_keeps_its_config_in_its_folder() {
        let folder = Path::new("work");
        assert_eq!(
            claude_code_config_path(Some(folder)),
            Some(folder.join(".claude.json"))
        );
    }

    #[test]
    fn the_default_account_clears_an_inherited_folder() {
        let command = claude_command(Path::new("claude"), None);
        let cleared = command
            .get_envs()
            .any(|(name, value)| name == CONFIG_DIR_VARIABLE && value.is_none());
        assert!(cleared);
    }

    #[test]
    fn claude_code_registration_reads_the_user_config() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join(".claude.json");
        let (bridge, socket) = (bridge(dir.path()), dir.path().join("mcp.sock"));
        std::fs::write(&config, r#"{"projects":{},"mcpServers":{"other":{}}}"#).unwrap();
        assert_eq!(
            claude_code_registration(&config, &bridge, &socket),
            Registration::NotRegistered
        );
        let entry = json!({ "type": "stdio", "command": bridge.display().to_string(),
            "args": ["--socket", socket.display().to_string()], "env": {} });
        std::fs::write(
            &config,
            json!({ "mcpServers": { "oxbow": entry } }).to_string(),
        )
        .unwrap();
        assert_eq!(
            claude_code_registration(&config, &bridge, &socket),
            Registration::Registered
        );
    }
}
