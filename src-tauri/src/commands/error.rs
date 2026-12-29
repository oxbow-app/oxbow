use serde::Serialize;

use crate::admin::AdminRefusal;
use crate::backup::BackupError;
use crate::connections::ConnectionServiceError;
use crate::ddl::ApplySchemaChangesError;
use crate::ddl::DdlError;
use crate::definitions::{DefinitionOutcome, DefinitionRefusal};
use crate::domain::DriverError;
use crate::edits::ApplyEditsError;
use crate::edits::EditError;
use crate::export::ExportError;
use crate::export::ExportServiceError;
use crate::history::HistoryError;
use crate::import::ImportError;
use crate::import::ImportServiceError;
use crate::mcp::{AccountClient, McpApp};
use crate::plan::ExplainError;
use crate::saved_queries::SavedQueryError;
use crate::sessions::{SessionError, TransactionRefusal};
use crate::sql::ExplainRefusal;
use crate::sql::ReadOnlyRefusal;
use crate::sql_files::SqlFileError;
use crate::tunnel::TunnelError;
use crate::updates::UpdateError;

/// Every error a command returns to the frontend: one JSON object with a `kind` tag, unique across all
/// variants of all wrapped errors, so the frontend switches on `kind` alone.
///
/// The wrapped errors are already secret-free (fixed messages, redacted driver text); nothing here adds
/// configs or passwords.
#[derive(Debug, thiserror::Error, Serialize)]
#[serde(untagged)]
pub enum CommandError {
    /// `unsupportedEngine`, `unreachable`, `authenticationFailed`, `accessDenied`,
    /// `unsupportedAuthentication`, `databaseNotFound`, `tls`, `clientCertificate`, `query`, `cancelled`,
    /// `timedOut`, `connectionLost`, `sinkClosed`.
    #[error(transparent)]
    Driver(#[from] DriverError),
    /// `corrupt`, `unsupportedVersion`, `io` (connections file) and `unavailable`, `backend` (Keychain).
    #[error(transparent)]
    Connection(#[from] ConnectionServiceError),
    /// `historyIo` (query history file).
    #[error(transparent)]
    History(#[from] HistoryError),
    #[error(transparent)]
    Failure(#[from] CommandFailure),
    /// `writeFailed`, `tooManyRows`, `notText`, `needsLoadedRows`, `rowOutOfRange`, `columnOutOfRange`,
    /// `emptyTableName`.
    #[error(transparent)]
    Export(#[from] ExportError),
    /// `fileUnreadable`, `unknownImportFormat`, `notUtf8`, `malformedRow`, `wrongValueCount`,
    /// `spreadsheetUnreadable`, `sheetNotFound`, `cellError`, `invalidJson`, `notAnObject`, `noFileColumns`.
    #[error(transparent)]
    Import(#[from] ImportError),
    /// `savedQueriesCorrupt`, `savedQueriesUnsupportedVersion`, `savedQueriesIo`, `savedQueryNotFound`,
    /// `emptyQueryName`, `queryFolderNotFound`, `emptyFolderName`.
    #[error(transparent)]
    SavedQuery(#[from] SavedQueryError),
    /// `sqlFileMissing`, `sqlFileNotText`, `sqlFileChanged`, `sqlFileIo`.
    #[error(transparent)]
    SqlFile(#[from] SqlFileError),
    /// `sshUnreachable`, `sshAuthFailed`, `sshKey`, `sshAgent`, `sshUnknownHostKey`, `sshHostKeyMismatch`,
    /// `sshForwardRefused`, `sshKnownHosts`.
    #[error(transparent)]
    Tunnel(#[from] TunnelError),
    /// `updateCheckFailed`, `updateDownloadFailed`, `updateNotSigned`, `updateInstallFailed`, `noUpdatePending`,
    /// `updatePreferencesIo`.
    #[error(transparent)]
    Update(#[from] UpdateError),
    /// `backupWriteFailed`, `backupStopped`, `backupUnreadableRows`, `backupListFailed`,
    /// `restoreFileUnreadable`, `restoreFileNotText`, `restoreIntoReadOnly`, `restoreIntoNotEmpty`,
    /// `restoreNotConfirmed`, `restoreFailed`, `restoreStopped`.
    #[error(transparent)]
    Backup(#[from] BackupError),
}

/// The errors that only exist at the command level.
#[derive(Debug, thiserror::Error, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CommandFailure {
    #[error("session {session_id} is not open")]
    SessionNotFound { session_id: String },
    #[error("connection {connection_id} is not saved")]
    ConnectionNotFound { connection_id: String },
    /// The result was released or its session closed.
    #[error("result {result_id} is not available")]
    ResultNotFound { result_id: String },
    /// Change `index` of an `apply_edits` call could not be turned into SQL; nothing was sent.
    #[error("change {index} is invalid: {error}")]
    InvalidChange { index: usize, error: EditError },
    /// The server rejected change `index`; everything was rolled back.
    #[error("change {index} failed: {error}")]
    ChangeFailed { index: usize, error: DriverError },
    /// Update or delete `index` did not affect exactly one row; everything was rolled back.
    #[error("change {index} affected {rows_affected:?} rows instead of 1")]
    RowCountMismatch {
        index: usize,
        rows_affected: Option<u64>,
    },
    /// The session's connection was lost under the statement, or a transaction was lost with it; the
    /// statement is not re-run. `reconnected`: the session has a new connection and can be used again.
    #[error("{message}")]
    ConnectionReset {
        statement_may_have_run: bool,
        transaction_lost: bool,
        reconnected: bool,
        message: String,
    },
    /// `mcp.json` or the MCP activity log could not be read or written.
    #[error("{message}")]
    McpSettings { message: String },
    /// The `claude` command is not installed where Oxbow looks; `command` is what to run by hand.
    #[error("Claude Code was not found")]
    ClaudeCodeNotFound { command: String },
    /// `claude mcp add` ran and failed; `message` is its output.
    #[error("{message}")]
    ClaudeCodeFailed { message: String },
    /// The folder chosen as another account of `client` is its default account's own (`~/.claude`, Codex's
    /// home, or the home folder for Gemini CLI), which the client's main row already covers.
    #[error("that folder is the default account's")]
    DefaultAccountFolder { client: AccountClient },
    /// `app`'s config could not be updated (it is not valid JSON or TOML, or not writable); `message` says why.
    #[error("{message}")]
    McpAppFailed { app: McpApp, message: String },
    /// Schema change `index` of an `apply_schema_changes` or `preview_schema_changes` call could not be
    /// turned into DDL; nothing was sent.
    #[error("schema change {index} is invalid: {error}")]
    InvalidSchemaChange { index: usize, error: DdlError },
    /// The server rejected schema changes `index` to `last`, sent as one statement (the same change unless
    /// MySQL got several in one `ALTER TABLE`). The first `applied` changes stay applied: none when the
    /// engine rolled the batch back (PostgreSQL), every change before `index` when it cannot (MySQL).
    #[error("schema change {index} failed: {error}")]
    SchemaChangeFailed {
        index: usize,
        last: usize,
        applied: usize,
        error: DriverError,
    },
    /// `BEGIN` or `COMMIT` of an `apply_edits` or `apply_schema_changes` call or an import failed; nothing
    /// was committed.
    #[error("the transaction failed: {error}")]
    TransactionFailed { error: DriverError },
    /// An import names a file column the file does not have (it changed since the preview).
    #[error("the file has no column {name}")]
    UnknownSourceColumn { name: String },
    /// An import names a column the table does not have.
    #[error("the table has no column {name}")]
    UnknownTargetColumn { name: String },
    /// An import with no column to import.
    #[error("no column is imported")]
    NothingToImport,
    /// The table an import would create cannot be turned into `CREATE TABLE`.
    #[error("the new table is invalid: {error}")]
    InvalidNewTable { error: DdlError },
    /// The server refused to create the table an import would fill.
    #[error("the table could not be created: {error}")]
    CreateTableFailed { error: DriverError },
    /// The server rejected row `row` of the file (from 1, header not counted); nothing was imported.
    #[error("row {row} failed: {error}")]
    ImportRowFailed { row: u64, error: DriverError },
    /// The user stopped the import; nothing was imported.
    #[error("the import was stopped")]
    ImportStopped,
    /// A plan was asked for something that cannot have one (several statements, a statement that already
    /// starts with `EXPLAIN`), or with run times for a statement that may not run for it; nothing was sent.
    #[error("no plan: {reason}")]
    ExplainRefused { reason: ExplainRefusal },
    /// The connection is read only and the statement would change something; nothing was sent.
    #[error("the connection is read only: {reason}")]
    ReadOnlyConnection { reason: ReadOnlyRefusal },
    /// The statement uses the query parameter `name`, which was given no value; nothing was sent.
    #[error("no value for the parameter {name}")]
    MissingParameter { name: String },
    /// A server administration request Oxbow refused before sending anything.
    #[error("refused: {reason}")]
    AdminRefused { reason: AdminRefusal },
    /// The session's open transaction stopped the statement or the work; nothing was sent. `reason` is
    /// `implicitCommit`, `transactionOpen` or `transactionFailed`.
    #[error("refused: {reason}")]
    TransactionRefused { reason: TransactionRefusal },
    /// A new definition of a function, procedure or trigger Oxbow refused before sending anything.
    #[error("refused: {reason}")]
    DefinitionRefused { reason: DefinitionRefusal },
    /// The server rejected a new definition. `line` is the script line it pointed at (1-based), when it did;
    /// `outcome` says whether the object still has its old definition.
    #[error("the definition failed: {error}")]
    DefinitionFailed {
        line: Option<u32>,
        outcome: DefinitionOutcome,
        error: DriverError,
    },
}

impl From<ExplainError> for CommandError {
    fn from(error: ExplainError) -> Self {
        match error {
            ExplainError::Refused(reason) => CommandFailure::ExplainRefused { reason }.into(),
            ExplainError::Session(error) => error.into(),
        }
    }
}

impl From<SessionError> for CommandError {
    fn from(error: SessionError) -> Self {
        match error {
            SessionError::SessionNotFound { session_id } => {
                CommandFailure::SessionNotFound { session_id }.into()
            }
            SessionError::ConnectionNotFound { connection_id } => {
                CommandFailure::ConnectionNotFound { connection_id }.into()
            }
            SessionError::ResultNotFound { result_id } => {
                CommandFailure::ResultNotFound { result_id }.into()
            }
            SessionError::ConnectionReset(reset) => CommandFailure::ConnectionReset {
                statement_may_have_run: reset.statement_may_have_run,
                transaction_lost: reset.transaction_lost,
                reconnected: reset.reconnect_error.is_none(),
                message: reset.to_string(),
            }
            .into(),
            SessionError::Connection(error) => error.into(),
            SessionError::Driver(error) => error.into(),
            SessionError::Tunnel(error) => error.into(),
            SessionError::ReadOnly(reason) => CommandFailure::ReadOnlyConnection { reason }.into(),
            SessionError::MissingParameter(missing) => {
                CommandFailure::MissingParameter { name: missing.name }.into()
            }
            SessionError::Transaction(reason) => {
                CommandFailure::TransactionRefused { reason }.into()
            }
        }
    }
}

impl From<ExportServiceError> for CommandError {
    fn from(error: ExportServiceError) -> Self {
        match error {
            ExportServiceError::Session(error) => error.into(),
            ExportServiceError::Driver(error) => error.into(),
            ExportServiceError::Export(error) => error.into(),
        }
    }
}

impl From<ApplyEditsError> for CommandError {
    fn from(error: ApplyEditsError) -> Self {
        let failure = match error {
            ApplyEditsError::InvalidChange { index, source } => CommandFailure::InvalidChange {
                index,
                error: source,
            },
            ApplyEditsError::ChangeFailed { index, source } => CommandFailure::ChangeFailed {
                index,
                error: source,
            },
            ApplyEditsError::RowCountMismatch {
                index,
                rows_affected,
            } => CommandFailure::RowCountMismatch {
                index,
                rows_affected,
            },
            ApplyEditsError::Transaction { source } => {
                CommandFailure::TransactionFailed { error: source }
            }
        };
        failure.into()
    }
}

impl From<ApplySchemaChangesError> for CommandError {
    fn from(error: ApplySchemaChangesError) -> Self {
        let failure = match error {
            ApplySchemaChangesError::InvalidChange(invalid) => {
                CommandFailure::InvalidSchemaChange {
                    index: invalid.index,
                    error: invalid.error,
                }
            }
            ApplySchemaChangesError::ChangeFailed {
                index,
                last,
                applied,
                source,
            } => CommandFailure::SchemaChangeFailed {
                index,
                last,
                applied,
                error: source,
            },
            ApplySchemaChangesError::Transaction { source } => {
                CommandFailure::TransactionFailed { error: source }
            }
        };
        failure.into()
    }
}

impl From<ImportServiceError> for CommandError {
    fn from(error: ImportServiceError) -> Self {
        let failure = match error {
            ImportServiceError::File(error) => return error.into(),
            ImportServiceError::Driver(error) => return error.into(),
            ImportServiceError::UnknownSourceColumn { name } => {
                CommandFailure::UnknownSourceColumn { name }
            }
            ImportServiceError::UnknownTargetColumn { name } => {
                CommandFailure::UnknownTargetColumn { name }
            }
            ImportServiceError::NothingToImport => CommandFailure::NothingToImport,
            ImportServiceError::InvalidNewTable { source } => {
                CommandFailure::InvalidNewTable { error: source }
            }
            ImportServiceError::CreateTableFailed { source } => {
                CommandFailure::CreateTableFailed { error: source }
            }
            ImportServiceError::RowFailed { row, source } => {
                CommandFailure::ImportRowFailed { row, error: source }
            }
            ImportServiceError::Cancelled => CommandFailure::ImportStopped,
            ImportServiceError::Transaction { source } => {
                CommandFailure::TransactionFailed { error: source }
            }
        };
        failure.into()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::connections::ConnectionStoreError;
    use crate::secrets::SecretError;

    fn to_json(error: impl Into<CommandError>) -> serde_json::Value {
        serde_json::to_value(error.into()).unwrap()
    }

    #[test]
    fn driver_errors_keep_their_own_kind() {
        assert_eq!(
            to_json(DriverError::Cancelled),
            json!({ "kind": "cancelled" })
        );
    }

    #[test]
    fn a_timeout_is_not_a_cancel() {
        assert_eq!(
            to_json(DriverError::TimedOut { seconds: 30 }),
            json!({ "kind": "timedOut", "seconds": 30 })
        );
    }

    #[test]
    fn connection_store_errors_keep_their_own_kind() {
        let error = ConnectionServiceError::from(ConnectionStoreError::Corrupt);

        assert_eq!(to_json(error), json!({ "kind": "corrupt" }));
    }

    #[test]
    fn secret_errors_keep_their_own_kind() {
        let error = ConnectionServiceError::from(SecretError::Unavailable);

        assert_eq!(to_json(error), json!({ "kind": "unavailable" }));
    }

    #[test]
    fn a_missing_session_is_session_not_found() {
        let error = SessionError::SessionNotFound {
            session_id: "session-1".into(),
        };

        assert_eq!(
            to_json(error),
            json!({ "kind": "sessionNotFound", "sessionId": "session-1" })
        );
    }

    #[test]
    fn a_connection_reset_says_whether_the_session_reconnected() {
        let error = SessionError::ConnectionReset(crate::sessions::ConnectionReset {
            statement_may_have_run: true,
            transaction_lost: false,
            reconnect_error: None,
            cause: "server closed the connection".into(),
        });

        let json = to_json(error);

        assert_eq!(json["kind"], "connectionReset");
        assert_eq!(json["statementMayHaveRun"], true);
        assert_eq!(json["transactionLost"], false);
        assert_eq!(json["reconnected"], true);
        assert!(json["message"].as_str().unwrap().contains("run it again"));
    }

    #[test]
    fn a_session_driver_error_is_the_driver_error() {
        let error = SessionError::Driver(DriverError::SinkClosed);

        assert_eq!(to_json(error), json!({ "kind": "sinkClosed" }));
    }

    #[test]
    fn a_session_tunnel_error_keeps_its_ssh_kind() {
        let error = SessionError::Tunnel(TunnelError::SshAuthFailed {
            message: "the password for deploy was not accepted".into(),
        });

        assert_eq!(to_json(error)["kind"], "sshAuthFailed");
    }

    #[test]
    fn export_errors_keep_their_own_kind() {
        let error = ExportServiceError::from(ExportError::RowOutOfRange { index: 7 });

        assert_eq!(
            to_json(error),
            json!({ "kind": "rowOutOfRange", "index": 7 })
        );
    }

    #[test]
    fn a_failed_change_nests_the_driver_error() {
        let error = ApplyEditsError::ChangeFailed {
            index: 2,
            source: DriverError::Query {
                message: "duplicate key".into(),
                code: Some("23505".into()),
            },
        };

        assert_eq!(
            to_json(error),
            json!({
                "kind": "changeFailed",
                "index": 2,
                "error": { "kind": "query", "message": "duplicate key", "code": "23505" }
            })
        );
    }

    #[test]
    fn a_row_count_mismatch_reports_the_rows_affected() {
        let error = ApplyEditsError::RowCountMismatch {
            index: 0,
            rows_affected: Some(3),
        };

        assert_eq!(
            to_json(error),
            json!({ "kind": "rowCountMismatch", "index": 0, "rowsAffected": 3 })
        );
    }

    #[test]
    fn an_io_error_does_not_leak_its_source() {
        let error = ConnectionServiceError::from(ConnectionStoreError::from(
            std::io::Error::other("/Users/someone/secret/path"),
        ));

        assert_eq!(to_json(error), json!({ "kind": "io" }));
    }
}
