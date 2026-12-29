//! `LocatedExecutor` for SQLite: the statement runs on the session's connection, and the offset SQLite gives
//! for an error found while preparing it (`sqlite3_error_offset`) gives the line.

use async_trait::async_trait;

use crate::domain::{DriverError, StatementFailure, line_of_byte};
use crate::drivers::LocatedExecutor;

use super::errors::driver_error;
use super::session::SqliteSession;

#[async_trait]
impl LocatedExecutor for SqliteSession {
    async fn execute_located(&self, sql: &str) -> Result<(), StatementFailure> {
        let owned = sql.to_owned();
        self.with_connection(move |connection| {
            Ok(connection.execute_batch(&owned).map_err(located))
        })
        .await?
    }
}

/// The failure, with the line of a prepare error's offset. The message leaves out the SQL that
/// `rusqlite` would print after it: the user is looking at it.
fn located(error: rusqlite::Error) -> StatementFailure {
    let rusqlite::Error::SqlInputError {
        error: failure,
        msg,
        sql,
        offset,
    } = error
    else {
        return driver_error(error).into();
    };
    StatementFailure {
        error: DriverError::Query {
            message: msg,
            code: Some(failure.extended_code.to_string()),
        },
        line: usize::try_from(offset)
            .ok()
            .and_then(|at| line_of_byte(&sql, at)),
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    #[test]
    fn a_syntax_error_names_its_line_without_repeating_the_sql() {
        let connection = Connection::open_in_memory().unwrap();
        let sql = "CREATE TABLE t (a int);\n";
        connection.execute_batch(sql).unwrap();

        let failure = located(
            connection
                .execute_batch("CREATE TRIGGER t_ai AFTER INSERT ON t\nBEGIN\n  SELEC 1;\nEND")
                .unwrap_err(),
        );

        assert_eq!(failure.line, Some(3));
        let DriverError::Query { message, .. } = failure.error else {
            panic!("expected a query error");
        };
        assert!(!message.contains("CREATE TRIGGER"), "{message}");
    }
}
