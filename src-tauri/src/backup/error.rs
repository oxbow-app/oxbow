use serde::Serialize;

use crate::commands::CommandError;
use crate::domain::DriverError;
use crate::sessions::SessionError;

/// Why a backup or a restore did not finish, as the frontend hears it. Every `kind` is unique across all
/// command errors, so the frontend switches on `kind` alone.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BackupError {
    /// The backup file or its folder could not be written; no file was left behind.
    #[error("the backup could not be written: {message}")]
    BackupWriteFailed { message: String },
    /// The user stopped the backup; no file was left behind.
    #[error("the backup was stopped")]
    BackupStopped,
    /// The server handed back a row the backup cannot write down.
    #[error("the rows of {table} could not be read as text")]
    BackupUnreadableRows { table: String },
    /// The list of backups Oxbow remembers could not be read or written.
    #[error("the list of backups could not be used: {message}")]
    BackupListFailed { message: String },
    /// The file to restore could not be opened or read, or is not a gzip file although named like one.
    #[error("the file could not be read: {message}")]
    RestoreFileUnreadable { message: String },
    /// The file is not UTF-8 text, so it is not a script Oxbow can run (a dump with raw binary values).
    #[error("the file is not UTF-8 text")]
    RestoreFileNotText,
    /// The connection is read only: it refuses every statement a restore runs.
    #[error("the connection is read only")]
    RestoreIntoReadOnly,
    /// The database to restore into already holds `relations` tables or views.
    #[error("{database} is not empty")]
    RestoreIntoNotEmpty { database: String, relations: u64 },
    /// The connection is protected and the name typed to confirm is not the database's.
    #[error("the name typed does not match {database}")]
    RestoreNotConfirmed { database: String },
    /// The server rejected statement `statement` of the file (from 1). `rolled_back`: nothing of the
    /// restore was kept; otherwise `applied` lists what ran before it, in order.
    #[error("statement {statement} failed: {error}")]
    RestoreFailed {
        statement: u64,
        /// How the statement starts.
        excerpt: String,
        error: DriverError,
        rolled_back: bool,
        applied: Vec<String>,
    },
    /// The user stopped the restore; see [`BackupError::RestoreFailed`] for `rolled_back` and `applied`.
    #[error("the restore was stopped")]
    RestoreStopped {
        rolled_back: bool,
        applied: Vec<String>,
    },
}

/// Why a backup or restore command failed: one of its own reasons, or the session's or the server's.
#[derive(Debug, thiserror::Error)]
pub enum BackupServiceError {
    #[error(transparent)]
    Backup(#[from] BackupError),
    #[error(transparent)]
    Session(#[from] SessionError),
    #[error(transparent)]
    Driver(#[from] DriverError),
}

impl From<BackupServiceError> for CommandError {
    fn from(error: BackupServiceError) -> Self {
        match error {
            BackupServiceError::Backup(error) => error.into(),
            BackupServiceError::Session(error) => error.into(),
            BackupServiceError::Driver(error) => error.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_failed_restore_says_what_ran_and_whether_it_was_undone() {
        let error = BackupError::RestoreFailed {
            statement: 3,
            excerpt: "CREATE TABLE b".into(),
            error: DriverError::Query {
                message: "table b exists".into(),
                code: Some("1050".into()),
            },
            rolled_back: false,
            applied: vec!["CREATE TABLE a".into()],
        };

        assert_eq!(
            serde_json::to_value(&error).unwrap(),
            json!({
                "kind": "restoreFailed",
                "statement": 3,
                "excerpt": "CREATE TABLE b",
                "error": { "kind": "query", "message": "table b exists", "code": "1050" },
                "rolledBack": false,
                "applied": ["CREATE TABLE a"],
            })
        );
    }
}
