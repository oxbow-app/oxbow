//! What a single statement does, for callers that only allow some kinds (the MCP server runs reads only).
//!
//! This is a lexical check, the first of three layers: it errs on the side of rejecting, and
//! the read-only transaction and a read-only database user back it up. It never guarantees on its own that a
//! statement cannot write.

use super::dialect::Dialect;
use super::tokens::{Token, tokens};

/// The kind of a statement that passed the checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatementKind {
    /// Reads data or metadata only: `SELECT`, `WITH`, `VALUES`, `TABLE`, `SHOW`, `EXPLAIN`, `DESCRIBE`.
    Read,
    /// Changes rows: `INSERT`, `UPDATE`, `DELETE`, `MERGE`, `REPLACE`.
    Write,
    /// Changes the schema or privileges: `CREATE`, `ALTER`, `DROP`, `TRUNCATE`, `RENAME`, `COMMENT`, `GRANT`,
    /// `REVOKE`.
    Schema,
}

/// Why a statement was not classified. The message is meant for the agent, so it can correct itself.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Rejection {
    #[error("send exactly one statement")]
    NotOneStatement,
    #[error("`{0}` statements are not allowed")]
    UnsupportedStatement(String),
    #[error("`{0}` is not allowed in a read")]
    ForbiddenInRead(String),
    #[error("`{0}` is not allowed")]
    ForbiddenFunction(String),
    #[error("MySQL executable comments (`/*! */`) are not allowed")]
    ExecutableComment,
    /// A statement that is not a plain row change, where only one may run.
    #[error("`{0}` is not a row change")]
    NotRowChange(String),
    #[error("`{0}` is not allowed in a row change")]
    ForbiddenInRowChange(String),
}

const READ_STARTS: [&str; 8] = [
    "select", "with", "values", "table", "show", "explain", "describe", "desc",
];
const WRITE_STARTS: [&str; 5] = ["insert", "update", "delete", "merge", "replace"];
const SCHEMA_STARTS: [&str; 8] = [
    "create", "alter", "drop", "truncate", "rename", "comment", "grant", "revoke",
];

/// Words that turn a read into something else anywhere they appear: a data-modifying CTE (`WITH x AS (DELETE
/// ...)`), `SELECT ... INTO` (a new table in PostgreSQL, a file or variables in MySQL), row locks (`FOR UPDATE`,
/// `FOR SHARE`, `LOCK IN SHARE MODE`) and `EXPLAIN ANALYZE`, which runs the statement. A column named like one of
/// them must be quoted. `REPLACE` is missing on purpose: it is also a string function.
const FORBIDDEN_IN_READ: [&str; 9] = [
    "insert", "update", "delete", "merge", "into", "share", "lock", "analyze", "analyse",
];

/// The only statements [`classify_row_change`] accepts. `MERGE` and MySQL's `REPLACE` are left out: they are
/// harder to read at a glance in the activity log, and `REPLACE` deletes rows it does not name.
const ROW_CHANGE_STARTS: [&str; 3] = ["insert", "update", "delete"];

/// Words that make a row change do more than change rows: `RETURNING` would hand the changed rows to the
/// caller (the agent gets a count, never row data), and `INTO OUTFILE`/`DUMPFILE` write a server file from an
/// `INSERT ... SELECT`.
const FORBIDDEN_IN_ROW_CHANGE: [&str; 3] = ["returning", "outfile", "dumpfile"];

/// Functions with effects outside the transaction a read runs in: ending or signalling other sessions, reading
/// or writing server files, reaching other servers, taking locks a rollback does not release, changing settings.
/// Checked in every statement and in quoted identifiers too (`"pg_terminate_backend"(1)` is a call).
const FORBIDDEN_FUNCTIONS: [&str; 35] = [
    // PostgreSQL
    "pg_terminate_backend",
    "pg_cancel_backend",
    "pg_reload_conf",
    "pg_rotate_logfile",
    "pg_promote",
    "pg_read_file",
    "pg_read_binary_file",
    "pg_ls_dir",
    "pg_stat_file",
    "pg_file_write",
    "lo_import",
    "lo_export",
    "lo_from_bytea",
    "dblink",
    "dblink_exec",
    "dblink_connect",
    "dblink_send_query",
    "pg_advisory_lock",
    "pg_advisory_lock_shared",
    "pg_try_advisory_lock",
    "pg_try_advisory_lock_shared",
    "set_config",
    "pg_notify",
    "pg_logical_emit_message",
    // MySQL
    "load_file",
    "get_lock",
    "release_lock",
    "release_all_locks",
    "sys_exec",
    "sys_eval",
    // SQLite: off or absent in the bundled library; refused in case that ever changes.
    "load_extension",
    "fts3_tokenizer",
    "readfile",
    "writefile",
    "edit",
];

/// Classifies `statement`, which must hold exactly one statement of the engine that `dialect` describes.
pub(super) fn classify<D: Dialect>(
    dialect: &D,
    statement_count: usize,
    statement: &str,
) -> Result<StatementKind, Rejection> {
    if statement_count != 1 {
        return Err(Rejection::NotOneStatement);
    }
    let tokens = tokens(dialect, statement);
    for token in &tokens {
        match token {
            Token::ExecutableComment => return Err(Rejection::ExecutableComment),
            Token::Word(name) | Token::Quoted(name) if is_any(name, &FORBIDDEN_FUNCTIONS) => {
                return Err(Rejection::ForbiddenFunction(name.to_ascii_lowercase()));
            }
            _ => {}
        }
    }
    let mut words = tokens.iter().filter_map(|token| match token {
        Token::Word(word) => Some(*word),
        _ => None,
    });
    // A statement that starts with a quoted name or a parenthesis is nothing this classifies.
    let first = match tokens.first() {
        Some(Token::Word(word)) => *word,
        _ => return Err(Rejection::UnsupportedStatement(first_text(statement))),
    };
    words.next();
    if is_any(first, &WRITE_STARTS) {
        return Ok(StatementKind::Write);
    }
    if is_any(first, &SCHEMA_STARTS) {
        return Ok(StatementKind::Schema);
    }
    if !is_any(first, &READ_STARTS) {
        return Err(Rejection::UnsupportedStatement(first.to_ascii_uppercase()));
    }
    match words.find(|word| is_any(word, &FORBIDDEN_IN_READ)) {
        Some(word) => Err(Rejection::ForbiddenInRead(word.to_ascii_uppercase())),
        None => Ok(StatementKind::Read),
    }
}

/// Checks that `statement` is exactly one plain row change: an `INSERT`, `UPDATE` or `DELETE` without
/// `RETURNING` or a file target, and without the functions [`classify`] rejects everywhere. Anything else,
/// including schema changes, `SET`, `LOCK`, `CALL`, transaction control and data-modifying CTEs, is rejected.
pub(super) fn classify_row_change<D: Dialect>(
    dialect: &D,
    statement_count: usize,
    statement: &str,
) -> Result<(), Rejection> {
    let tokens = tokens(dialect, statement);
    let mut words = tokens.iter().filter_map(|token| match token {
        Token::Word(word) => Some(*word),
        _ => None,
    });
    let first = words.next().unwrap_or_default().to_ascii_uppercase();
    match classify(dialect, statement_count, statement) {
        Ok(StatementKind::Write) => {}
        // A read that writes (`WITH x AS (DELETE ...) SELECT`) is still no plain row change.
        Ok(StatementKind::Read | StatementKind::Schema) | Err(Rejection::ForbiddenInRead(_)) => {
            return Err(Rejection::NotRowChange(first));
        }
        Err(rejection) => return Err(rejection),
    }
    if !is_any(&first, &ROW_CHANGE_STARTS) {
        return Err(Rejection::NotRowChange(first));
    }
    match words.find(|word| is_any(word, &FORBIDDEN_IN_ROW_CHANGE)) {
        Some(word) => Err(Rejection::ForbiddenInRowChange(word.to_ascii_uppercase())),
        None => Ok(()),
    }
}

fn is_any(word: &str, list: &[&str]) -> bool {
    list.iter().any(|item| word.eq_ignore_ascii_case(item))
}

/// The start of a statement the classifier could not read, for the rejection message.
fn first_text(statement: &str) -> String {
    statement.chars().take(20).collect()
}
