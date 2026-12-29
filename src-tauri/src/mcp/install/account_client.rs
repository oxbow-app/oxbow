//! The clients that can keep a second account in a folder of its own, chosen with an environment variable:
//!
//! - Claude Code: `CLAUDE_CONFIG_DIR`, the folder itself (by default `~/.claude`).
//! - Codex: `CODEX_HOME`, whose `config.toml` holds the servers (by default `~/.codex`).
//! - Gemini CLI: `GEMINI_CLI_HOME`, which gets a `.gemini` folder of its own (by default the home folder).
//!
//! The other apps keep one fixed config file, so they have no second account to add Oxbow to.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{McpApp, claude_code, codex, home};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccountClient {
    ClaudeCode,
    Codex,
    GeminiCli,
}

impl AccountClient {
    /// The client of `app`'s other accounts, if it can have them.
    pub fn of_app(app: McpApp) -> Option<AccountClient> {
        match app {
            McpApp::Codex => Some(AccountClient::Codex),
            McpApp::GeminiCli => Some(AccountClient::GeminiCli),
            McpApp::ClaudeDesktop | McpApp::Cursor | McpApp::Windsurf | McpApp::Antigravity => None,
        }
    }

    /// The app whose config file Oxbow edits for this client; none for Claude Code, whose CLI does it.
    pub fn app(self) -> Option<McpApp> {
        match self {
            AccountClient::ClaudeCode => None,
            AccountClient::Codex => Some(McpApp::Codex),
            AccountClient::GeminiCli => Some(McpApp::GeminiCli),
        }
    }

    /// The folder of the account the client's main row covers; choosing it as another account is refused.
    /// Blocking the first time for Codex, which may read `$CODEX_HOME` from the login shell.
    pub fn default_folder(self) -> Option<PathBuf> {
        match self {
            AccountClient::ClaudeCode => claude_code::claude_code_default_folder(),
            AccountClient::Codex => home().map(|home| codex::codex_home(&home)),
            AccountClient::GeminiCli => home(),
        }
    }

    /// The config file of the account kept in `folder`, the folder its variable points at.
    pub fn config_in(self, folder: &Path) -> PathBuf {
        match self {
            AccountClient::ClaudeCode => folder.join(claude_code::CONFIG_FILE),
            AccountClient::Codex => folder.join("config.toml"),
            AccountClient::GeminiCli => folder.join(".gemini/settings.json"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_client_reads_its_own_file_in_the_folder() {
        let folder = Path::new("/home/me/work");
        assert_eq!(
            AccountClient::ClaudeCode.config_in(folder),
            folder.join(".claude.json")
        );
        assert_eq!(
            AccountClient::Codex.config_in(folder),
            folder.join("config.toml")
        );
        assert_eq!(
            AccountClient::GeminiCli.config_in(folder),
            folder.join(".gemini/settings.json")
        );
    }

    #[test]
    fn only_codex_and_gemini_cli_have_other_accounts_among_the_apps() {
        let with_accounts: Vec<McpApp> = McpApp::ALL
            .into_iter()
            .filter(|app| AccountClient::of_app(*app).is_some())
            .collect();
        assert_eq!(with_accounts, vec![McpApp::Codex, McpApp::GeminiCli]);
    }
}
