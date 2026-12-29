//! The MCP clients Oxbow registers itself with by editing their config file. Where each keeps its servers:
//!
//! - Claude Desktop: `claude_desktop_config.json` in its folder of the system's app config:
//!   `~/Library/Application Support/Claude` on macOS, `%APPDATA%\Claude` on Windows, `~/.config/Claude` on
//!   Linux. Its MSIX package on Windows keeps it elsewhere (see `windows_claude_desktop_dir`).
//! - Cursor: its global `~/.cursor/mcp.json` (a project's `.cursor/mcp.json` adds to it).
//! - Windsurf: `~/.codeium/windsurf/mcp_config.json`, its only MCP config.
//! - Codex: `config.toml` in `$CODEX_HOME` (by default `~/.codex`), shared by its CLI, app and IDE extension.
//! - Antigravity: `~/.gemini/config/mcp_config.json`, shared by Antigravity 2.0, its IDE and its CLI.
//! - Gemini CLI: its user settings, `~/.gemini/settings.json`.
//!
//! Every path but Claude Desktop's is under the home folder on all three systems (`%USERPROFILE%` on Windows).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{DISPLAY_SERVER_NAME, InstallError, Registration, codex, home, json_config};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum McpApp {
    ClaudeDesktop,
    Cursor,
    Codex,
    Windsurf,
    Antigravity,
    GeminiCli,
}

impl McpApp {
    /// Every app, in the order Settings lists them.
    pub const ALL: [McpApp; 6] = [
        McpApp::ClaudeDesktop,
        McpApp::Cursor,
        McpApp::Codex,
        McpApp::Windsurf,
        McpApp::Antigravity,
        McpApp::GeminiCli,
    ];

    /// The app's config file, if the home directory is known. Blocking the first time for Codex, which may
    /// read `$CODEX_HOME` from the login shell.
    pub fn config_path(self) -> Option<PathBuf> {
        home().map(|home| self.config_in(&home, codex::codex_home))
    }

    fn config_in(self, home: &Path, codex_home: impl FnOnce(&Path) -> PathBuf) -> PathBuf {
        match self {
            McpApp::ClaudeDesktop => claude_desktop_dir(home).join("claude_desktop_config.json"),
            McpApp::Cursor => home.join(".cursor/mcp.json"),
            McpApp::Codex => codex_home(home).join("config.toml"),
            McpApp::Windsurf => home.join(".codeium/windsurf/mcp_config.json"),
            McpApp::Antigravity => home.join(".gemini/config/mcp_config.json"),
            McpApp::GeminiCli => home.join(".gemini/settings.json"),
        }
    }

    /// Registers this bridge in the app's `config`, replacing an earlier Oxbow entry. Blocking.
    pub fn add(self, config: &Path, bridge: &Path, socket: &Path) -> Result<(), InstallError> {
        match self {
            McpApp::Codex => codex::add(config, bridge, socket),
            McpApp::ClaudeDesktop
            | McpApp::Cursor
            | McpApp::Windsurf
            | McpApp::Antigravity
            | McpApp::GeminiCli => json_config::add(config, DISPLAY_SERVER_NAME, bridge, socket),
        }
    }

    /// Takes Oxbow out of the app's `config`, leaving the rest. Blocking.
    pub fn remove(self, config: &Path) -> Result<(), InstallError> {
        match self {
            McpApp::Codex => codex::remove(config),
            McpApp::ClaudeDesktop
            | McpApp::Cursor
            | McpApp::Windsurf
            | McpApp::Antigravity
            | McpApp::GeminiCli => json_config::remove(config, DISPLAY_SERVER_NAME),
        }
    }

    /// Whether the app's `config` registers this bridge.
    pub fn registration(self, config: &Path, bridge: &Path, socket: &Path) -> Registration {
        match self {
            McpApp::Codex => codex::registration(config, bridge, socket),
            McpApp::ClaudeDesktop
            | McpApp::Cursor
            | McpApp::Windsurf
            | McpApp::Antigravity
            | McpApp::GeminiCli => {
                json_config::registration(config, DISPLAY_SERVER_NAME, bridge, socket)
            }
        }
    }
}

/// The folder where Claude Desktop keeps its configuration.
#[cfg(not(windows))]
fn claude_desktop_dir(home: &Path) -> PathBuf {
    app_config_dir(home).join("Claude")
}

#[cfg(windows)]
fn claude_desktop_dir(home: &Path) -> PathBuf {
    windows_claude_desktop_dir(
        absolute_var("LOCALAPPDATA").as_deref(),
        &app_config_dir(home),
    )
}

/// The package families Claude Desktop has shipped its MSIX under.
#[cfg(any(windows, test))]
const CLAUDE_PACKAGE_FAMILIES: [&str; 2] =
    ["Claude_pzs8sxrjxfjjc", "AnthropicPBC.Claude_fnn82j28hfe8t"];

/// Claude Desktop's folder on Windows. The installer from claude.ai (Squirrel) uses `%APPDATA%\Claude`, and so
/// does the MSIX package when that folder already exists. Otherwise Windows gives the package its own copy,
/// `%LOCALAPPDATA%\Packages\<family>\LocalCache\Roaming\Claude`, which wins over `%APPDATA%\Claude` when both
/// exist, and on some Windows builds the package moves the folder to
/// `%LOCALAPPDATA%\Claude-Data\<family in lowercase>`. The package's folder under `Packages` exists only while
/// the package is installed.
#[cfg(any(windows, test))]
fn windows_claude_desktop_dir(local_app_data: Option<&Path>, app_data: &Path) -> PathBuf {
    let squirrel = app_data.join("Claude");
    let Some(local_app_data) = local_app_data else {
        return squirrel;
    };
    let Some(family) = CLAUDE_PACKAGE_FAMILIES
        .iter()
        .find(|family| local_app_data.join("Packages").join(family).is_dir())
    else {
        return squirrel;
    };
    let moved = local_app_data
        .join("Claude-Data")
        .join(family.to_lowercase());
    let package_copy = local_app_data
        .join("Packages")
        .join(family)
        .join("LocalCache")
        .join("Roaming")
        .join("Claude");
    [moved, package_copy]
        .into_iter()
        .find(|dir| dir.is_dir())
        .unwrap_or(squirrel)
}

/// The system's folder for app configuration, where Claude Desktop keeps its own.
#[cfg(target_os = "macos")]
fn app_config_dir(home: &Path) -> PathBuf {
    home.join("Library/Application Support")
}

/// `%APPDATA%` (the roaming app data folder), which a domain may redirect away from the profile folder.
#[cfg(windows)]
fn app_config_dir(home: &Path) -> PathBuf {
    absolute_var("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming"))
}

/// `$XDG_CONFIG_HOME`, by default `~/.config`.
#[cfg(not(any(target_os = "macos", windows)))]
fn app_config_dir(home: &Path) -> PathBuf {
    absolute_var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"))
}

#[cfg(not(target_os = "macos"))]
fn absolute_var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

#[cfg(test)]
mod tests {
    use super::super::testing::bridge;
    use super::*;

    #[test]
    fn each_app_is_registered_in_its_own_file() {
        let home = tempfile::tempdir().unwrap();
        let (bridge, socket) = (bridge(home.path()), home.path().join("mcp.sock"));
        for app in McpApp::ALL {
            let config = app.config_in(home.path(), |home| home.join(".codex"));
            app.add(&config, &bridge, &socket).unwrap();
            assert_eq!(
                app.registration(&config, &bridge, &socket),
                Registration::Registered,
                "{app:?}"
            );
        }
        for app in McpApp::ALL {
            let config = app.config_in(home.path(), |home| home.join(".codex"));
            app.remove(&config).unwrap();
            assert_eq!(
                app.registration(&config, &bridge, &socket),
                Registration::NotRegistered,
                "{app:?}"
            );
        }
        let gemini = home.path().join(".gemini");
        assert!(gemini.join("config/mcp_config.json").is_file());
        assert!(gemini.join("settings.json").is_file());
        assert!(home.path().join(".codex/config.toml").is_file());
        assert!(home.path().join(".cursor/mcp.json").is_file());
        assert!(
            home.path()
                .join(".codeium/windsurf/mcp_config.json")
                .is_file()
        );
    }

    /// Claude Desktop's folder with these package families installed, these folders under `Claude-Data`, and
    /// these families' copies of `Roaming\Claude`, relative to a temporary root.
    fn claude_desktop_dir_with(
        packages: &[&str],
        moved: &[&str],
        package_copies: &[&str],
    ) -> (tempfile::TempDir, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let local = root.path().join("Local");
        for family in packages {
            std::fs::create_dir_all(local.join("Packages").join(family)).unwrap();
        }
        for family in package_copies {
            let copy = local
                .join("Packages")
                .join(family)
                .join("LocalCache/Roaming/Claude");
            std::fs::create_dir_all(copy).unwrap();
        }
        for family in moved {
            std::fs::create_dir_all(local.join("Claude-Data").join(family)).unwrap();
        }
        let dir = windows_claude_desktop_dir(Some(&local), &root.path().join("Roaming"));
        let relative = dir.strip_prefix(root.path()).unwrap().to_path_buf();
        (root, relative)
    }

    #[test]
    fn claude_desktop_without_a_package_uses_roaming_app_data() {
        let (_root, dir) = claude_desktop_dir_with(&[], &["claude_pzs8sxrjxfjjc"], &[]);
        assert_eq!(dir, Path::new("Roaming/Claude"));
        let app_data = Path::new("/Roaming");
        assert_eq!(
            windows_claude_desktop_dir(None, app_data),
            app_data.join("Claude")
        );
    }

    #[test]
    fn claude_desktop_from_a_package_without_its_own_folder_uses_roaming_app_data() {
        let (_root, dir) = claude_desktop_dir_with(&["Claude_pzs8sxrjxfjjc"], &[], &[]);
        assert_eq!(dir, Path::new("Roaming/Claude"));
    }

    #[test]
    fn claude_desktop_from_a_package_uses_its_copy_of_roaming_app_data() {
        let (_root, dir) =
            claude_desktop_dir_with(&["Claude_pzs8sxrjxfjjc"], &[], &["Claude_pzs8sxrjxfjjc"]);
        assert_eq!(
            dir,
            Path::new("Local/Packages/Claude_pzs8sxrjxfjjc/LocalCache/Roaming/Claude")
        );
    }

    #[test]
    fn claude_desktop_from_a_package_uses_the_folder_it_moved_to() {
        let (_root, dir) = claude_desktop_dir_with(
            &["AnthropicPBC.Claude_fnn82j28hfe8t"],
            &["claude_pzs8sxrjxfjjc", "anthropicpbc.claude_fnn82j28hfe8t"],
            &["AnthropicPBC.Claude_fnn82j28hfe8t"],
        );
        assert_eq!(
            dir,
            Path::new("Local/Claude-Data/anthropicpbc.claude_fnn82j28hfe8t")
        );
    }
}
