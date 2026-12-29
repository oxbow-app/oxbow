//! `LocatedExecutor` for MySQL and MariaDB: the statement goes as one text query (a routine body's `;` needs no
//! `DELIMITER` on the wire), and a syntax error's `... at line N` gives the line.

use async_trait::async_trait;
use mysql_async::Error;
use mysql_async::prelude::Queryable;

use crate::domain::StatementFailure;
use crate::drivers::LocatedExecutor;

use super::introspection::session_error;
use super::session::MySqlSession;

/// `ER_PARSE_ERROR`: "You have an error in your SQL syntax; ... near '...' at line N".
const ER_PARSE_ERROR: u16 = 1064;

#[async_trait]
impl LocatedExecutor for MySqlSession {
    async fn execute_located(&self, sql: &str) -> Result<(), StatementFailure> {
        let outcome = self.conn.lock().await.query_drop(sql).await;
        outcome.map_err(|error| {
            let line = error_line(&error);
            StatementFailure {
                error: session_error(error),
                line,
            }
        })
    }
}

fn error_line(error: &Error) -> Option<u32> {
    match error {
        Error::Server(server) if server.code == ER_PARSE_ERROR => line_in_message(&server.message),
        _ => None,
    }
}

/// The `N` of the last `at line N` in a server message.
fn line_in_message(message: &str) -> Option<u32> {
    let (_, after) = message.rsplit_once("at line ")?;
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_syntax_error_names_its_line() {
        let message = "You have an error in your SQL syntax; check the manual that corresponds to your \
                       MySQL server version for the right syntax to use near 'selec 1' at line 3";

        assert_eq!(line_in_message(message), Some(3));
    }

    #[test]
    fn a_message_without_a_line_has_none() {
        assert_eq!(line_in_message("Table 'x' doesn't exist"), None);
    }
}
