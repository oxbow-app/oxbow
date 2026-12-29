//! Manual commit mode and the transaction a window's session has open (see `SessionPool`).
//!
//! The transaction belongs to the session's connection, which every tab of the window shares, so the mode
//! is the session's, not a tab's: a per-tab switch would still put the other tabs' statements, the table
//! pages and the grid edits inside the same transaction. Agents never see it: the MCP server opens sessions
//! of its own.

use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;

use crate::domain::EngineKind;
use crate::drivers::SessionSnapshot;

/// Starts the transaction manual commit mode opens; every engine Oxbow supports reads `BEGIN` the same.
pub(crate) const BEGIN: &str = "BEGIN";
pub(crate) const COMMIT: &str = "COMMIT";
pub(crate) const ROLLBACK: &str = "ROLLBACK";
/// A row count inside the user's transaction runs under this savepoint (see
/// `TableReader::count_table_rows`).
pub(crate) const COUNT_SAVEPOINT: &str = "SAVEPOINT oxbow_row_count";
pub(crate) const ROLLBACK_TO_COUNT_SAVEPOINT: &str = "ROLLBACK TO SAVEPOINT oxbow_row_count";
pub(crate) const RELEASE_COUNT_SAVEPOINT: &str = "RELEASE SAVEPOINT oxbow_row_count";

/// What the window shows about the session's transaction. Sent as the Tauri event `session-transaction`
/// and returned by the transaction commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionState {
    /// Statements wait in a transaction for Commit or Roll Back instead of committing one by one.
    pub manual_commit: bool,
    /// A transaction is open on the connection: the one manual commit mode opened, or a `BEGIN` the user ran.
    pub open: bool,
    /// A statement failed inside it and the engine aborted it: only Roll Back ends it.
    pub failed: bool,
    /// Statements and saved grid edits that ran inside the open transaction.
    pub statements: u64,
    /// The engine commits the open transaction by itself before a schema change (MySQL, MariaDB), so the
    /// window warns before one runs.
    pub schema_changes_commit: bool,
}

/// A [`TransactionState`] for the session `session_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionEvent {
    pub session_id: String,
    #[serde(flatten)]
    pub state: TransactionState,
}

/// Receives every [`TransactionEvent`]. The app forwards them to the window; tests record them.
pub type TransactionListener = Arc<dyn Fn(TransactionEvent) + Send + Sync>;

/// Why a statement or a use of the session was refused because of the open transaction. Nothing was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
pub enum TransactionRefusal {
    /// The statement changes the schema, and the engine would commit the open transaction before it. Run
    /// it again allowing that, or end the transaction first.
    #[error("the statement would commit the open transaction")]
    ImplicitCommit,
    /// The work runs a transaction of its own (an import, schema changes from the diagram), which would end
    /// the open one.
    #[error("a transaction is open")]
    TransactionOpen,
    /// A statement failed inside the open transaction, so it can only be rolled back.
    #[error("the open transaction failed")]
    TransactionFailed,
}

/// The session's commit mode and how many statements ran inside its open transaction.
#[derive(Debug, Default)]
pub(crate) struct TransactionTrack {
    inner: Mutex<Track>,
}

#[derive(Debug, Default, Clone, Copy)]
struct Track {
    manual: bool,
    /// In manual mode, plain reads open the transaction too (Settings > General), as most SQL clients do.
    begin_on_reads: bool,
    statements: u64,
}

impl TransactionTrack {
    pub(crate) fn is_manual(&self) -> bool {
        self.lock().manual
    }

    pub(crate) fn set_manual(&self, manual: bool) {
        self.lock().manual = manual;
    }

    pub(crate) fn begins_on_reads(&self) -> bool {
        self.lock().begin_on_reads
    }

    pub(crate) fn set_begin_on_reads(&self, begin_on_reads: bool) {
        self.lock().begin_on_reads = begin_on_reads;
    }

    /// Counts `count` statements that ran, when a transaction is open after them; otherwise the count
    /// starts again, as the transaction ended (a `COMMIT`, or MySQL committing before a schema change).
    pub(crate) fn ran(&self, count: u64, in_transaction: bool) {
        let mut track = self.lock();
        track.statements = if in_transaction {
            track.statements + count
        } else {
            0
        };
    }

    /// The transaction ended (Commit, Roll Back, or a reconnect that lost it).
    pub(crate) fn ended(&self) {
        self.lock().statements = 0;
    }

    pub(crate) fn state(&self, engine: EngineKind, snapshot: &SessionSnapshot) -> TransactionState {
        let track = *self.lock();
        TransactionState {
            manual_commit: track.manual,
            open: snapshot.in_transaction,
            failed: snapshot.in_transaction && snapshot.transaction_failed,
            statements: if snapshot.in_transaction {
                track.statements
            } else {
                0
            },
            schema_changes_commit: !crate::ddl::transactional_ddl(engine),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Track> {
        // Only plain values are written under the lock, so a poisoned lock still holds valid ones.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Whether `sql` starts, ends or marks a transaction itself (`BEGIN`, `START TRANSACTION`, `COMMIT`,
/// `ROLLBACK`, `SAVEPOINT`...), so manual commit mode must not open one before it.
pub(crate) fn controls_transaction(sql: &str) -> bool {
    let Some(first) = first_word(sql) else {
        return false;
    };
    [
        "BEGIN",
        "START",
        "COMMIT",
        "ROLLBACK",
        "END",
        "ABORT",
        "SAVEPOINT",
        "RELEASE",
    ]
    .iter()
    .any(|word| first.eq_ignore_ascii_case(word))
}

/// The first word of `sql`, after whitespace and leading `--` and `/* */` comments.
fn first_word(sql: &str) -> Option<&str> {
    let mut rest = sql.trim_start();
    loop {
        if let Some(comment) = rest.strip_prefix("--") {
            rest = comment.find('\n').map_or("", |end| &comment[end..]);
        } else if let Some(comment) = rest.strip_prefix("/*") {
            rest = comment.find("*/").map_or("", |end| &comment[end + 2..]);
        } else {
            break;
        }
        rest = rest.trim_start();
    }
    rest.split(|character: char| !character.is_ascii_alphabetic())
        .next()
        .filter(|word| !word.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(in_transaction: bool, transaction_failed: bool) -> SessionSnapshot {
        SessionSnapshot {
            in_transaction,
            transaction_failed,
            ..SessionSnapshot::default()
        }
    }

    #[test]
    fn transaction_control_is_recognized_after_comments() {
        for sql in [
            "BEGIN",
            "start transaction",
            "-- done\nCOMMIT",
            "/* undo */ rollback to savepoint a",
            "SAVEPOINT a",
            "release savepoint a",
            "END",
        ] {
            assert!(controls_transaction(sql), "{sql}");
        }
        for sql in [
            "SELECT 1",
            "UPDATE t SET a = 1",
            "",
            "-- BEGIN",
            "BEGINNING",
        ] {
            assert!(!controls_transaction(sql), "{sql}");
        }
    }

    #[test]
    fn statements_count_while_the_transaction_is_open_and_start_again_after_it() {
        let track = TransactionTrack::default();

        track.ran(1, true);
        track.ran(2, true);
        assert_eq!(
            track
                .state(EngineKind::Postgres, &snapshot(true, false))
                .statements,
            3
        );

        track.ran(1, false);
        track.ran(1, true);
        assert_eq!(
            track
                .state(EngineKind::Postgres, &snapshot(true, false))
                .statements,
            1
        );
    }

    #[test]
    fn a_closed_transaction_shows_no_statements_and_no_failure() {
        let track = TransactionTrack::default();
        track.ran(4, true);

        let state = track.state(EngineKind::Postgres, &snapshot(false, true));

        assert!(!state.open);
        assert!(!state.failed);
        assert_eq!(state.statements, 0);
    }

    #[test]
    fn only_engines_without_transactional_ddl_warn_about_schema_changes() {
        let track = TransactionTrack::default();
        let commits = |engine| {
            track
                .state(engine, &snapshot(true, false))
                .schema_changes_commit
        };

        assert!(commits(EngineKind::MySql));
        assert!(commits(EngineKind::MariaDb));
        assert!(!commits(EngineKind::Postgres));
        assert!(!commits(EngineKind::Sqlite));
    }

    #[test]
    fn states_serialize_in_camel_case() {
        let event = TransactionEvent {
            session_id: "session-1".into(),
            state: TransactionState {
                manual_commit: true,
                open: true,
                failed: false,
                statements: 2,
                schema_changes_commit: false,
            },
        };

        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            serde_json::json!({
                "sessionId": "session-1",
                "manualCommit": true,
                "open": true,
                "failed": false,
                "statements": 2,
                "schemaChangesCommit": false
            })
        );
    }
}
