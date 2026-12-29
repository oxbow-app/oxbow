//! Which statements a read-only connection refuses before sending them.
//!
//! The session's own read-only mode (see the drivers) is what stops writes. This lexical check is the layer in
//! front of it: it turns a write into a clear refusal instead of a server error, and it refuses the statements
//! that would switch that mode off (`SET ... READ WRITE`, `RESET ALL`), which the server would happily run. Like
//! [`super::classify`], it errs on the side of refusing.

use serde::Serialize;

use super::classify::{StatementKind, classify};
use super::dialect::Dialect;
use super::splitter;
use super::tokens::{Token, tokens};

/// Why a read-only connection refuses a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
pub enum ReadOnlyRefusal {
    /// `INSERT`, `UPDATE`, `DELETE`, `MERGE`, `REPLACE`.
    #[error("the statement changes data")]
    ChangesData,
    /// `CREATE`, `ALTER`, `DROP` and the other schema and privilege changes.
    #[error("the statement changes the schema")]
    ChangesSchema,
    /// A `SET`, `RESET`, `DISCARD ALL`, `BEGIN` or `START TRANSACTION` that would make the session writable.
    #[error("the statement would turn read-only mode off")]
    TurnsOffReadOnly,
    /// A MySQL executable comment (`/*! ... */`), whose SQL this check cannot see.
    #[error("the statement hides SQL in an executable comment")]
    ExecutableComment,
    /// Server administration that changes something: creating or dropping a database, changing users or
    /// privileges, cancelling another session's query or ending it. Refused before any SQL is built, not
    /// found by the lexical check.
    #[error("the action changes the server")]
    ChangesServer,
}

/// Settings that make a session writable when a `SET`, `RESET` or `PRAGMA` changes them: PostgreSQL's
/// `default_transaction_read_only` and `transaction_read_only`, MySQL's `transaction_read_only`, `tx_read_only`
/// and the server-wide `read_only`, `super_read_only`, and SQLite's `query_only`. MySQL's `@@session.x` gives
/// the word `x`. Only those statements count, so a column named `read_only` can still be read.
const READ_ONLY_SETTINGS: [&str; 6] = [
    "default_transaction_read_only",
    "transaction_read_only",
    "tx_read_only",
    "read_only",
    "super_read_only",
    "query_only",
];

/// The statements that change a setting.
const SETTING_STARTS: [&str; 3] = ["set", "reset", "pragma"];

/// PostgreSQL's function form of `SET`, refused in any statement.
const SET_FUNCTION: &str = "set_config";

/// Checks every statement of `script` for a read-only connection of the engine `dialect` describes.
pub(super) fn check<D: Dialect>(dialect: &D, script: &str) -> Result<(), ReadOnlyRefusal> {
    splitter::split(dialect, script)
        .iter()
        .try_for_each(|span| check_statement(dialect, span.text(script)))
}

fn check_statement<D: Dialect>(dialect: &D, statement: &str) -> Result<(), ReadOnlyRefusal> {
    let tokens = tokens(dialect, statement);
    if tokens.contains(&Token::ExecutableComment) {
        return Err(ReadOnlyRefusal::ExecutableComment);
    }
    match classify(dialect, 1, statement) {
        Ok(StatementKind::Write) => return Err(ReadOnlyRefusal::ChangesData),
        Ok(StatementKind::Schema) => return Err(ReadOnlyRefusal::ChangesSchema),
        Ok(StatementKind::Read) | Err(_) => {}
    }
    let words: Vec<&str> = tokens
        .iter()
        .filter_map(|token| match token {
            Token::Word(word) | Token::Quoted(word) => Some(*word),
            Token::ExecutableComment => None,
        })
        .collect();
    if turns_off_read_only(&words) {
        return Err(ReadOnlyRefusal::TurnsOffReadOnly);
    }
    Ok(())
}

/// `READ WRITE` anywhere (`BEGIN READ WRITE`, `SET SESSION TRANSACTION READ WRITE`, `SET SESSION
/// CHARACTERISTICS AS TRANSACTION READ WRITE`), a `SET`, `RESET` or `PRAGMA` of a read-only setting, a call of
/// `set_config`, or a statement that resets every setting (`RESET ALL`, `DISCARD ALL`).
fn turns_off_read_only(words: &[&str]) -> bool {
    let read_write = words
        .windows(2)
        .any(|pair| pair[0].eq_ignore_ascii_case("read") && pair[1].eq_ignore_ascii_case("write"));
    let calls_set_function = words
        .iter()
        .any(|word| word.eq_ignore_ascii_case(SET_FUNCTION));
    let Some((first, rest)) = words.split_first() else {
        return read_write;
    };
    let changes_setting =
        is_any(first, &SETTING_STARTS) && rest.iter().any(|word| is_any(word, &READ_ONLY_SETTINGS));
    let resets_all = (first.eq_ignore_ascii_case("reset") || first.eq_ignore_ascii_case("discard"))
        && rest
            .first()
            .is_some_and(|word| word.eq_ignore_ascii_case("all"));
    read_write || calls_set_function || changes_setting || resets_all
}

fn is_any(word: &str, list: &[&str]) -> bool {
    list.iter().any(|item| word.eq_ignore_ascii_case(item))
}

#[cfg(test)]
mod tests {
    use super::ReadOnlyRefusal;
    use crate::domain::EngineKind;
    use crate::sql::check_read_only;

    const PG: EngineKind = EngineKind::Postgres;
    const MY: EngineKind = EngineKind::MySql;
    const LITE: EngineKind = EngineKind::Sqlite;

    #[test]
    fn reads_and_harmless_settings_run() {
        for sql in [
            "SELECT * FROM people",
            "SELECT read_only FROM files",
            "SET search_path TO app",
            "BEGIN",
            "BEGIN READ ONLY",
            "COMMIT",
            "EXPLAIN SELECT 1",
            "SELECT 'SET transaction_read_only = off'",
        ] {
            assert_eq!(check_read_only(PG, sql), Ok(()), "{sql}");
        }
        assert_eq!(
            check_read_only(MY, "SELECT @@transaction_read_only"),
            Ok(())
        );
        assert_eq!(check_read_only(MY, "USE shop"), Ok(()));
    }

    #[test]
    fn writes_and_schema_changes_are_refused() {
        assert_eq!(
            check_read_only(PG, "UPDATE people SET name = 'x'"),
            Err(ReadOnlyRefusal::ChangesData)
        );
        assert_eq!(
            check_read_only(LITE, "DROP TABLE people"),
            Err(ReadOnlyRefusal::ChangesSchema)
        );
    }

    #[test]
    fn a_script_is_refused_when_any_statement_is() {
        assert_eq!(
            check_read_only(PG, "SELECT 1; DELETE FROM people; SELECT 2"),
            Err(ReadOnlyRefusal::ChangesData)
        );
    }

    #[test]
    fn statements_that_turn_read_only_off_are_refused() {
        for (engine, sql) in [
            (PG, "SET default_transaction_read_only = off"),
            (PG, "set SESSION characteristics as transaction read write"),
            (PG, "BEGIN READ WRITE"),
            (
                PG,
                "START TRANSACTION ISOLATION LEVEL SERIALIZABLE, READ WRITE",
            ),
            (PG, "RESET ALL"),
            (PG, "RESET default_transaction_read_only"),
            (PG, "DISCARD ALL"),
            (
                PG,
                "SELECT set_config('default_transaction_read_only', 'off', false)",
            ),
            (MY, "SET SESSION TRANSACTION READ WRITE"),
            (MY, "SET @@session.transaction_read_only = 0"),
            (MY, "SET tx_read_only = OFF"),
            (MY, "START TRANSACTION READ WRITE"),
            (LITE, "PRAGMA query_only = 0"),
        ] {
            assert_eq!(
                check_read_only(engine, sql),
                Err(ReadOnlyRefusal::TurnsOffReadOnly),
                "{sql}"
            );
        }
    }

    #[test]
    fn mysql_executable_comments_are_refused() {
        assert_eq!(
            check_read_only(MY, "/*!80000 SET SESSION TRANSACTION READ WRITE */"),
            Err(ReadOnlyRefusal::ExecutableComment)
        );
    }

    #[test]
    fn the_refusal_serializes_in_camel_case() {
        assert_eq!(
            serde_json::to_value(ReadOnlyRefusal::TurnsOffReadOnly).unwrap(),
            "turnsOffReadOnly"
        );
    }
}
