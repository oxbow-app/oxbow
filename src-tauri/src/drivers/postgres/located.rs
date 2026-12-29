//! `LocatedExecutor` for PostgreSQL: the statement goes through the simple query protocol, so a dollar-quoted
//! body needs nothing special, and the server's error position gives the line. A syntax error inside a
//! PL/pgSQL body is reported at its place in the `CREATE FUNCTION` text, so it lands on the right line too.

use async_trait::async_trait;
use tokio_postgres::error::ErrorPosition;

use crate::domain::{StatementFailure, line_of_char};
use crate::drivers::LocatedExecutor;

use super::errors::{self, Phase};
use super::session::PostgresSession;

#[async_trait]
impl LocatedExecutor for PostgresSession {
    async fn execute_located(&self, sql: &str) -> Result<(), StatementFailure> {
        self.client.batch_execute(sql).await.map_err(|error| {
            let position = error.as_db_error().and_then(|db_error| db_error.position());
            let line = match position {
                Some(ErrorPosition::Original(position)) => usize::try_from(*position)
                    .ok()
                    .and_then(|at| line_of_char(sql, at)),
                Some(ErrorPosition::Internal { .. }) | None => None,
            };
            StatementFailure {
                error: errors::map_error(&error, Phase::Session),
                line,
            }
        })
    }
}
