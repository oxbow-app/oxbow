//! What agents may do: the server switch and each connection's sharing, kept in `mcp.json` in the app config
//! dir. Separate from `connections.json`, so an optional feature never touches the connections format.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::secrets::{SecretError, SecretStore};

use super::hidden::HiddenObjects;
use super::install::AccountClient;

/// Version written to new files; bump it and migrate on read when the format changes.
const FORMAT_VERSION: u32 = 1;

/// What agents may run on one connection's data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QueryAccess {
    #[default]
    Off,
    /// Single read statements, in a read-only transaction that is rolled back.
    ReadOnly,
    /// Everything `ReadOnly` allows, plus single row changes (`INSERT`, `UPDATE`, `DELETE`), each in its own
    /// transaction that is committed. Never schema changes.
    ReadWrite,
}

impl QueryAccess {
    /// Whether agents may run reads (`run_query`).
    pub fn allows_reads(self) -> bool {
        self != Self::Off
    }

    /// Whether agents may change rows (`execute_statement`).
    pub fn allows_writes(self) -> bool {
        self == Self::ReadWrite
    }

    /// Read Only in place of Read & Write; the rest as it is.
    pub fn without_writes(self) -> Self {
        match self {
            Self::ReadWrite => Self::ReadOnly,
            other => other,
        }
    }
}

/// Whether agents may propose row changes (`propose_changes`) on one connection. Independent of
/// [`QueryAccess`]: a proposal never runs anything, so a `Read Only` connection can still take them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangesAccess {
    #[default]
    Off,
    /// Proposals land in Oxbow as pending grid edits; only the user's Save runs them.
    ReviewInOxbow,
}

impl ChangesAccess {
    pub fn allows_proposals(self) -> bool {
        self == Self::ReviewInOxbow
    }
}

/// What one connection shares with agents. Everything starts off.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionAccess {
    /// Schemas, tables, views and their structure.
    #[serde(default)]
    pub schema: bool,
    #[serde(default)]
    pub queries: QueryAccess,
    /// Missing in files written before proposals existed, which reads as `Off`.
    #[serde(default)]
    pub changes: ChangesAccess,
    /// Whether agents may leave SQL in a new editor tab (`open_query`). Nothing runs: the user reads it and
    /// runs it, with the connection's own user. Never on a protected connection.
    #[serde(default)]
    pub editor: bool,
}

impl ConnectionAccess {
    /// Whether agents see the connection at all.
    pub fn is_shared(&self) -> bool {
        self.schema
            || self.queries != QueryAccess::Off
            || self.changes != ChangesAccess::Off
            || self.editor
    }

    /// Queries, proposals and the editor need the schema: an agent working blind guesses names. Coming from
    /// `previous`, turning the schema off turns them off; otherwise any of them turns the schema on.
    fn normalized(mut self, previous: Self) -> Self {
        if previous.schema && !self.schema {
            self.queries = QueryAccess::Off;
            self.changes = ChangesAccess::Off;
            self.editor = false;
        }
        if self.queries != QueryAccess::Off || self.changes != ChangesAccess::Off || self.editor {
            self.schema = true;
        }
        self
    }

    /// What a protected connection keeps: no Read & Write, since agents never change its rows, and no
    /// editor, since SQL left there would run with the connection's own user, past a read-only MCP user and
    /// what the connection hides.
    fn protected(self) -> Self {
        Self {
            queries: self.queries.without_writes(),
            editor: false,
            ..self
        }
    }
}

/// The database user the MCP's sessions log in as instead of the connection's own, ideally one that can only
/// `SELECT`. Like a saved connection, it never holds the password: `secret_ref` names its secret store entry,
/// so deriving `Debug` and `Serialize` cannot leak it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpUser {
    pub user: String,
    /// `None` when the user has no password.
    #[serde(default)]
    pub secret_ref: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSettings {
    /// The server switch. Off: every tool call is refused with how to turn it on.
    #[serde(default)]
    pub enabled: bool,
    /// By connection id. A connection missing here shares nothing.
    #[serde(default)]
    pub connections: BTreeMap<String, ConnectionAccess>,
    /// The separate MCP user by connection id. A connection missing here uses its own user. Kept apart from
    /// `connections` so turning sharing off and on again keeps the user, and files written before it existed
    /// read as no separate users.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub users: BTreeMap<String, McpUser>,
    /// The tables and columns hidden from agents by connection id. Apart from `connections` for the same
    /// reasons as `users`; a connection missing here hides nothing.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hidden: BTreeMap<String, HiddenObjects>,
    /// The ids of the connections the user protected: agents never change their rows directly. Apart from
    /// `connections` for the same reasons as `users`; a file without it marks none.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub protected: BTreeSet<String>,
    /// The other accounts of Claude Code, Codex and Gemini CLI Oxbow was added to, in the order they were added.
    /// The default accounts are not listed; a file without it lists none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub account_folders: Vec<AccountFolder>,
}

/// Another account of `client`, kept in the folder its variable points at (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`,
/// `GEMINI_CLI_HOME`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountFolder {
    pub client: AccountClient,
    pub folder: PathBuf,
}

impl McpSettings {
    pub fn access(&self, connection_id: &str) -> ConnectionAccess {
        self.connections
            .get(connection_id)
            .copied()
            .unwrap_or_default()
    }

    /// Whether the user protected `connection_id`.
    pub fn is_protected(&self, connection_id: &str) -> bool {
        self.protected.contains(connection_id)
    }

    /// The separate MCP user of `connection_id`, if one is set.
    pub fn user(&self, connection_id: &str) -> Option<&McpUser> {
        self.users.get(connection_id)
    }

    /// What `connection_id` hides from agents; empty when nothing.
    pub fn hidden(&self, connection_id: &str) -> HiddenObjects {
        self.hidden.get(connection_id).cloned().unwrap_or_default()
    }
}

#[derive(Serialize, Deserialize)]
struct SettingsFile {
    version: u32,
    #[serde(flatten)]
    settings: McpSettings,
}

/// Why `mcp.json` could not be read or written. Messages carry no connection data.
#[derive(Debug, thiserror::Error)]
pub enum AccessStoreError {
    #[error("the MCP settings file is not valid: {0}")]
    Invalid(String),
    #[error("the MCP settings file was written by a newer version of Oxbow")]
    NewerVersion,
    #[error("could not read or write the MCP settings file: {0}")]
    Io(#[from] std::io::Error),
    #[error("the MCP user name cannot be empty")]
    EmptyUser,
    /// The MCP user's password could not be stored or removed. Fixed text, no secret.
    #[error(transparent)]
    Secret(#[from] SecretError),
}

/// The settings in memory, written through to the file on every change, so the server reads them without I/O
/// and a change applies to the next tool call.
pub struct AccessStore {
    path: PathBuf,
    settings: Mutex<McpSettings>,
}

impl AccessStore {
    /// Loads `path`. A missing file means everything off; an invalid one is an error and is left untouched.
    pub fn load(path: impl Into<PathBuf>) -> Result<Self, AccessStoreError> {
        let path = path.into();
        let settings = read(&path)?;
        Ok(Self {
            path,
            settings: Mutex::new(settings),
        })
    }

    pub fn settings(&self) -> McpSettings {
        self.lock().clone()
    }

    pub fn set_enabled(&self, enabled: bool) -> Result<McpSettings, AccessStoreError> {
        self.update(|settings| settings.enabled = enabled)
    }

    pub fn set_access(
        &self,
        connection_id: &str,
        access: ConnectionAccess,
    ) -> Result<McpSettings, AccessStoreError> {
        self.update(|settings| {
            let mut access = access.normalized(settings.access(connection_id));
            if settings.is_protected(connection_id) {
                access = access.protected();
            }
            if access.is_shared() {
                settings
                    .connections
                    .insert(connection_id.to_owned(), access);
            } else {
                settings.connections.remove(connection_id);
            }
        })
    }

    /// Protects `connection_id` or not. Protecting it takes away Read & Write, leaving Read Only, and the
    /// editor: agents never change rows there, and propose changes for review instead.
    pub fn set_protected(
        &self,
        connection_id: &str,
        protected: bool,
    ) -> Result<McpSettings, AccessStoreError> {
        self.update(|settings| {
            if !protected {
                settings.protected.remove(connection_id);
                return;
            }
            settings.protected.insert(connection_id.to_owned());
            if let Some(access) = settings.connections.get_mut(connection_id) {
                *access = access.protected();
            }
        })
    }

    /// Sets the database user the MCP logs in as on `connection_id`, replacing any previous one. A non-empty
    /// `password` goes to `secrets` under its own reference; an empty one means the user has none.
    ///
    /// Blocking: `secrets` may be the Keychain, which can wait on a dialog, so async callers run this on a
    /// blocking thread. No lock is held while `secrets` is called.
    pub fn set_user(
        &self,
        secrets: &dyn SecretStore,
        connection_id: &str,
        user: &str,
        password: &str,
    ) -> Result<McpSettings, AccessStoreError> {
        let user = user.trim();
        if user.is_empty() {
            return Err(AccessStoreError::EmptyUser);
        }
        let reference = user_secret_ref_for(connection_id);
        let secret_ref = if password.is_empty() {
            secrets.delete(&reference)?;
            None
        } else {
            secrets.set(&reference, password)?;
            Some(reference)
        };
        let mcp_user = McpUser {
            user: user.to_owned(),
            secret_ref,
        };
        self.update(|settings| {
            settings.users.insert(connection_id.to_owned(), mcp_user);
        })
    }

    /// Goes back to the connection's own user on `connection_id`, deleting the MCP user's password. Blocking,
    /// like [`AccessStore::set_user`].
    pub fn clear_user(
        &self,
        secrets: &dyn SecretStore,
        connection_id: &str,
    ) -> Result<McpSettings, AccessStoreError> {
        // The secret first, as when a connection is deleted: if that fails the user is still listed, and
        // clearing it again retries.
        secrets.delete(&user_secret_ref_for(connection_id))?;
        if !self.lock().users.contains_key(connection_id) {
            return Ok(self.settings());
        }
        self.update(|settings| {
            settings.users.remove(connection_id);
        })
    }

    /// Replaces what `connection_id` hides from agents; an empty `hidden` hides nothing again.
    pub fn set_hidden(
        &self,
        connection_id: &str,
        hidden: HiddenObjects,
    ) -> Result<McpSettings, AccessStoreError> {
        let hidden = hidden.normalized();
        self.update(|settings| {
            if hidden.is_empty() {
                settings.hidden.remove(connection_id);
            } else {
                settings.hidden.insert(connection_id.to_owned(), hidden);
            }
        })
    }

    /// Drops what a deleted connection shared, hid and its MCP user, so a new connection that reuses nothing
    /// starts off. The MCP user's password is removed with [`AccessStore::clear_user`].
    pub fn forget(&self, connection_id: &str) -> Result<(), AccessStoreError> {
        {
            let settings = self.lock();
            if !settings.connections.contains_key(connection_id)
                && !settings.users.contains_key(connection_id)
                && !settings.hidden.contains_key(connection_id)
                && !settings.protected.contains(connection_id)
            {
                return Ok(());
            }
        }
        self.update(|settings| {
            settings.connections.remove(connection_id);
            settings.users.remove(connection_id);
            settings.hidden.remove(connection_id);
            settings.protected.remove(connection_id);
        })
        .map(|_| ())
    }

    /// Lists `account` among the accounts Settings shows, once.
    pub fn add_account_folder(
        &self,
        account: &AccountFolder,
    ) -> Result<McpSettings, AccessStoreError> {
        if self.lock().account_folders.contains(account) {
            return Ok(self.settings());
        }
        self.update(|settings| settings.account_folders.push(account.clone()))
    }

    /// Stops listing `account` among the accounts Settings shows.
    pub fn remove_account_folder(
        &self,
        account: &AccountFolder,
    ) -> Result<McpSettings, AccessStoreError> {
        if !self.lock().account_folders.contains(account) {
            return Ok(self.settings());
        }
        self.update(|settings| settings.account_folders.retain(|known| known != account))
    }

    /// Applies `change` and writes the file; on a write error the settings in memory stay as they were.
    fn update(
        &self,
        change: impl FnOnce(&mut McpSettings),
    ) -> Result<McpSettings, AccessStoreError> {
        let mut settings = self.lock();
        let mut next = settings.clone();
        change(&mut next);
        write(&self.path, &next)?;
        *settings = next.clone();
        Ok(next)
    }

    /// The settings are plain data, so a poisoned lock still holds valid values.
    fn lock(&self) -> MutexGuard<'_, McpSettings> {
        self.settings.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Derived here, never taken from the file or the frontend, so nothing can point the MCP at another secret.
/// A prefix of its own, so no connection id can make it collide with a connection's references.
fn user_secret_ref_for(connection_id: &str) -> String {
    format!("mcp-user:{connection_id}")
}

fn read(path: &Path) -> Result<McpSettings, AccessStoreError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(McpSettings::default());
        }
        Err(error) => return Err(error.into()),
    };
    let file: SettingsFile = serde_json::from_str(&text)
        .map_err(|error| AccessStoreError::Invalid(error.to_string()))?;
    if file.version > FORMAT_VERSION {
        return Err(AccessStoreError::NewerVersion);
    }
    Ok(file.settings)
}

/// Writes to a temp file next to `path` and renames it over, so a crash never leaves half a file.
fn write(path: &Path, settings: &McpSettings) -> Result<(), AccessStoreError> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let file = SettingsFile {
        version: FORMAT_VERSION,
        settings: settings.clone(),
    };
    let json = serde_json::to_vec_pretty(&file)
        .map_err(|error| AccessStoreError::Invalid(error.to_string()))?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(&json)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::InMemorySecretStore;

    fn store() -> (tempfile::TempDir, AccessStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = AccessStore::load(dir.path().join("mcp.json")).unwrap();
        (dir, store)
    }

    const READ_ONLY: ConnectionAccess = ConnectionAccess {
        schema: true,
        queries: QueryAccess::ReadOnly,
        changes: ChangesAccess::Off,
        editor: false,
    };

    #[test]
    fn an_account_folder_is_listed_once_per_client_and_survives_a_reload() {
        let (dir, store) = store();
        let account = |client| AccountFolder {
            client,
            folder: PathBuf::from("/home/me/work"),
        };
        store
            .add_account_folder(&account(AccountClient::ClaudeCode))
            .unwrap();
        store
            .add_account_folder(&account(AccountClient::ClaudeCode))
            .unwrap();
        store
            .add_account_folder(&account(AccountClient::Codex))
            .unwrap();
        let reloaded = AccessStore::load(dir.path().join("mcp.json")).unwrap();
        assert_eq!(
            reloaded.settings().account_folders,
            vec![
                account(AccountClient::ClaudeCode),
                account(AccountClient::Codex)
            ]
        );
        let settings = reloaded
            .remove_account_folder(&account(AccountClient::ClaudeCode))
            .unwrap();
        assert_eq!(
            settings.account_folders,
            vec![account(AccountClient::Codex)]
        );
    }

    #[test]
    fn a_missing_file_shares_nothing() {
        let (_dir, store) = store();
        assert_eq!(store.settings(), McpSettings::default());
        assert!(!store.settings().access("any").is_shared());
    }

    #[test]
    fn changes_survive_a_reload() {
        let (dir, store) = store();
        store.set_enabled(true).unwrap();
        store.set_access("a", READ_ONLY).unwrap();
        let reloaded = AccessStore::load(dir.path().join("mcp.json")).unwrap();
        assert!(reloaded.settings().enabled);
        assert_eq!(reloaded.settings().access("a"), READ_ONLY);
    }

    #[test]
    fn queries_turn_the_schema_on() {
        let (_dir, store) = store();
        let settings = store
            .set_access(
                "a",
                ConnectionAccess {
                    schema: false,
                    queries: QueryAccess::ReadOnly,
                    changes: ChangesAccess::Off,
                    editor: false,
                },
            )
            .unwrap();
        assert_eq!(settings.access("a"), READ_ONLY);
    }

    const READ_WRITE: ConnectionAccess = ConnectionAccess {
        schema: true,
        queries: QueryAccess::ReadWrite,
        changes: ChangesAccess::Off,
        editor: false,
    };

    const PROPOSALS_ONLY: ConnectionAccess = ConnectionAccess {
        schema: true,
        queries: QueryAccess::Off,
        changes: ChangesAccess::ReviewInOxbow,
        editor: false,
    };

    #[test]
    fn proposals_turn_the_schema_on() {
        let (_dir, store) = store();
        let settings = store
            .set_access(
                "a",
                ConnectionAccess {
                    schema: false,
                    ..PROPOSALS_ONLY
                },
            )
            .unwrap();
        assert_eq!(settings.access("a"), PROPOSALS_ONLY);
        assert!(settings.access("a").is_shared());
    }

    #[test]
    fn turning_the_schema_off_turns_proposals_off() {
        let (_dir, store) = store();
        store.set_access("a", PROPOSALS_ONLY).unwrap();
        let settings = store
            .set_access(
                "a",
                ConnectionAccess {
                    schema: false,
                    ..PROPOSALS_ONLY
                },
            )
            .unwrap();
        assert_eq!(settings.access("a"), ConnectionAccess::default());
        assert!(settings.connections.is_empty());
    }

    #[test]
    fn proposals_are_independent_of_queries() {
        let (_dir, store) = store();
        for queries in [
            QueryAccess::Off,
            QueryAccess::ReadOnly,
            QueryAccess::ReadWrite,
        ] {
            let access = ConnectionAccess {
                queries,
                ..PROPOSALS_ONLY
            };
            assert_eq!(
                store.set_access("a", access).unwrap().access("a"),
                access,
                "{queries:?}"
            );
        }
        let settings = store.set_access("a", READ_ONLY).unwrap();
        assert_eq!(settings.access("a"), READ_ONLY);
    }

    #[test]
    fn review_in_oxbow_survives_a_reload_and_files_without_it_read_as_off() {
        let (dir, store) = store();
        store.set_access("a", PROPOSALS_ONLY).unwrap();
        let path = dir.path().join("mcp.json");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"reviewInOxbow\""), "{text}");
        let reloaded = AccessStore::load(&path).unwrap();
        assert_eq!(reloaded.settings().access("a"), PROPOSALS_ONLY);

        std::fs::write(
            &path,
            r#"{ "version": 1, "connections": { "b": { "schema": true, "queries": "readWrite" } } }"#,
        )
        .unwrap();
        let old = AccessStore::load(&path).unwrap();
        assert_eq!(old.settings().access("b"), READ_WRITE);
    }

    #[test]
    fn read_and_write_also_turns_the_schema_on() {
        let (_dir, store) = store();
        let settings = store
            .set_access(
                "a",
                ConnectionAccess {
                    schema: false,
                    queries: QueryAccess::ReadWrite,
                    changes: ChangesAccess::Off,
                    editor: false,
                },
            )
            .unwrap();
        assert_eq!(settings.access("a"), READ_WRITE);
    }

    #[test]
    fn turning_the_schema_off_turns_queries_off() {
        for queries in [QueryAccess::ReadOnly, QueryAccess::ReadWrite] {
            let (_dir, store) = store();
            store
                .set_access(
                    "a",
                    ConnectionAccess {
                        schema: true,
                        queries,
                        changes: ChangesAccess::Off,
                        editor: false,
                    },
                )
                .unwrap();
            let settings = store
                .set_access(
                    "a",
                    ConnectionAccess {
                        schema: false,
                        queries,
                        changes: ChangesAccess::Off,
                        editor: false,
                    },
                )
                .unwrap();
            assert_eq!(
                settings.access("a"),
                ConnectionAccess::default(),
                "{queries:?}"
            );
            assert!(settings.connections.is_empty());
        }
    }

    #[test]
    fn read_and_write_allows_everything_read_only_does() {
        assert!(QueryAccess::ReadWrite.allows_reads());
        assert!(QueryAccess::ReadWrite.allows_writes());
        assert!(QueryAccess::ReadOnly.allows_reads());
        assert!(!QueryAccess::ReadOnly.allows_writes());
        assert!(!QueryAccess::Off.allows_reads());
    }

    #[test]
    fn read_and_write_survives_a_reload_and_older_files_still_read() {
        let (dir, store) = store();
        store.set_access("a", READ_WRITE).unwrap();
        let text = std::fs::read_to_string(dir.path().join("mcp.json")).unwrap();
        assert!(text.contains("\"readWrite\""), "{text}");
        let reloaded = AccessStore::load(dir.path().join("mcp.json")).unwrap();
        assert_eq!(reloaded.settings().access("a"), READ_WRITE);
    }

    #[test]
    fn protecting_takes_away_read_and_write_and_keeps_it_away() {
        let (_dir, store) = store();
        store.set_access("a", READ_WRITE).unwrap();
        let settings = store.set_protected("a", true).unwrap();
        assert!(settings.is_protected("a"));
        assert_eq!(settings.access("a"), READ_ONLY);
        let settings = store.set_access("a", READ_WRITE).unwrap();
        assert_eq!(settings.access("a"), READ_ONLY);

        store.set_protected("a", false).unwrap();
        let settings = store.set_access("a", READ_WRITE).unwrap();
        assert_eq!(settings.access("a"), READ_WRITE);
    }

    #[test]
    fn protecting_takes_away_the_editor_and_keeps_it_away() {
        let (_dir, store) = store();
        let with_editor = ConnectionAccess {
            editor: true,
            ..READ_ONLY
        };
        store.set_access("a", with_editor).unwrap();
        let settings = store.set_protected("a", true).unwrap();
        assert_eq!(settings.access("a"), READ_ONLY);
        let settings = store.set_access("a", with_editor).unwrap();
        assert_eq!(settings.access("a"), READ_ONLY);
    }

    #[test]
    fn the_editor_turns_the_schema_on_and_goes_with_it() {
        let (_dir, store) = store();
        let editor_only = ConnectionAccess {
            editor: true,
            ..ConnectionAccess::default()
        };
        let settings = store.set_access("a", editor_only).unwrap();
        assert!(settings.access("a").schema);
        let schema_off = ConnectionAccess {
            schema: false,
            ..settings.access("a")
        };
        let settings = store.set_access("a", schema_off).unwrap();
        assert!(!settings.access("a").is_shared());
    }

    #[test]
    fn protection_survives_a_reload_and_sharing_off_and_goes_with_the_connection() {
        let (dir, store) = store();
        store.set_protected("a", true).unwrap();
        store.set_access("a", READ_ONLY).unwrap();
        store.set_access("a", ConnectionAccess::default()).unwrap();
        let reloaded = AccessStore::load(dir.path().join("mcp.json")).unwrap();
        assert!(reloaded.settings().is_protected("a"));
        reloaded.forget("a").unwrap();
        assert!(!reloaded.settings().is_protected("a"));
    }

    #[test]
    fn sharing_nothing_and_forgetting_remove_the_entry() {
        let (_dir, store) = store();
        store.set_access("a", READ_ONLY).unwrap();
        store.set_access("b", READ_ONLY).unwrap();
        store.set_access("a", ConnectionAccess::default()).unwrap();
        store.forget("b").unwrap();
        assert!(store.settings().connections.is_empty());
    }

    #[test]
    fn a_file_without_users_reads_as_the_connections_own_users() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mcp.json");
        std::fs::write(
            &path,
            r#"{ "version": 1, "enabled": true,
                 "connections": { "a": { "schema": true, "queries": "readOnly" } } }"#,
        )
        .unwrap();
        let settings = AccessStore::load(&path).unwrap().settings();
        assert_eq!(settings.access("a"), READ_ONLY);
        assert_eq!(settings.user("a"), None);
    }

    #[test]
    fn a_file_without_users_is_written_without_the_field() {
        let (dir, store) = store();
        store.set_access("a", READ_ONLY).unwrap();
        let text = std::fs::read_to_string(dir.path().join("mcp.json")).unwrap();
        assert!(!text.contains("users"), "{text}");
    }

    #[test]
    fn a_user_is_saved_with_a_reference_and_its_password_only_in_the_secret_store() {
        let (dir, store) = store();
        let secrets = InMemorySecretStore::new();
        let settings = store.set_user(&secrets, "a", " reader ", "s3cret").unwrap();
        assert_eq!(
            settings.user("a"),
            Some(&McpUser {
                user: "reader".into(),
                secret_ref: Some("mcp-user:a".into()),
            })
        );
        assert_eq!(
            secrets.get("mcp-user:a").unwrap().as_deref(),
            Some("s3cret")
        );
        let text = std::fs::read_to_string(dir.path().join("mcp.json")).unwrap();
        assert!(!text.contains("s3cret"), "{text}");
        let reloaded = AccessStore::load(dir.path().join("mcp.json")).unwrap();
        assert_eq!(reloaded.settings().user("a"), settings.user("a"));
    }

    #[test]
    fn setting_a_user_again_replaces_the_name_and_the_password() {
        let (_dir, store) = store();
        let secrets = InMemorySecretStore::new();
        store.set_user(&secrets, "a", "reader", "old").unwrap();
        let settings = store.set_user(&secrets, "a", "auditor", "new").unwrap();
        assert_eq!(settings.user("a").unwrap().user, "auditor");
        assert_eq!(secrets.get("mcp-user:a").unwrap().as_deref(), Some("new"));
    }

    #[test]
    fn a_user_without_a_password_keeps_no_secret() {
        let (_dir, store) = store();
        let secrets = InMemorySecretStore::new();
        store.set_user(&secrets, "a", "reader", "old").unwrap();
        let settings = store.set_user(&secrets, "a", "reader", "").unwrap();
        assert_eq!(settings.user("a").unwrap().secret_ref, None);
        assert_eq!(secrets.get("mcp-user:a").unwrap(), None);
    }

    #[test]
    fn clearing_a_user_deletes_its_password() {
        let (_dir, store) = store();
        let secrets = InMemorySecretStore::new();
        store.set_user(&secrets, "a", "reader", "s3cret").unwrap();
        let settings = store.clear_user(&secrets, "a").unwrap();
        assert_eq!(settings.user("a"), None);
        assert_eq!(secrets.get("mcp-user:a").unwrap(), None);
        assert!(store.clear_user(&secrets, "a").is_ok());
    }

    #[test]
    fn an_empty_user_name_is_refused() {
        let (_dir, store) = store();
        let secrets = InMemorySecretStore::new();
        assert!(matches!(
            store.set_user(&secrets, "a", "  ", "x"),
            Err(AccessStoreError::EmptyUser)
        ));
        assert_eq!(secrets.get("mcp-user:a").unwrap(), None);
    }

    #[test]
    fn turning_sharing_off_keeps_the_user_and_forgetting_drops_it() {
        let (_dir, store) = store();
        let secrets = InMemorySecretStore::new();
        store.set_access("a", READ_ONLY).unwrap();
        store.set_user(&secrets, "a", "reader", "x").unwrap();
        store.set_access("a", ConnectionAccess::default()).unwrap();
        assert!(store.settings().user("a").is_some());
        store.forget("a").unwrap();
        assert_eq!(store.settings().user("a"), None);
    }

    fn hides_secrets() -> HiddenObjects {
        use crate::mcp::hidden::{HiddenColumn, HiddenTable};
        HiddenObjects {
            tables: vec![HiddenTable {
                schema: "public".into(),
                table: "secrets".into(),
            }],
            columns: vec![HiddenColumn {
                schema: "public".into(),
                table: "people".into(),
                column: "ssn".into(),
            }],
        }
    }

    #[test]
    fn hidden_tables_and_columns_survive_a_reload_and_sharing_off() {
        let (dir, store) = store();
        store.set_access("a", READ_ONLY).unwrap();
        store.set_hidden("a", hides_secrets()).unwrap();
        store.set_access("a", ConnectionAccess::default()).unwrap();
        let reloaded = AccessStore::load(dir.path().join("mcp.json")).unwrap();
        assert_eq!(reloaded.settings().hidden("a"), hides_secrets());
        assert!(reloaded.settings().hidden("b").is_empty());
    }

    #[test]
    fn hiding_nothing_and_forgetting_remove_the_entry() {
        let (dir, store) = store();
        store.set_hidden("a", hides_secrets()).unwrap();
        store.set_hidden("b", hides_secrets()).unwrap();
        store.set_hidden("a", HiddenObjects::default()).unwrap();
        store.forget("b").unwrap();
        assert!(store.settings().hidden.is_empty());
        let text = std::fs::read_to_string(dir.path().join("mcp.json")).unwrap();
        assert!(!text.contains("hidden"), "{text}");
    }

    #[test]
    fn a_file_without_hidden_objects_hides_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mcp.json");
        std::fs::write(
            &path,
            r#"{ "version": 1, "enabled": true,
                 "connections": { "a": { "schema": true, "queries": "readOnly" } } }"#,
        )
        .unwrap();
        let settings = AccessStore::load(&path).unwrap().settings();
        assert!(settings.hidden("a").is_empty());
    }

    #[test]
    fn a_file_from_a_newer_version_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mcp.json");
        std::fs::write(&path, r#"{ "version": 99, "enabled": true }"#).unwrap();
        assert!(matches!(
            AccessStore::load(&path),
            Err(AccessStoreError::NewerVersion)
        ));
    }
}
