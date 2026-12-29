//! A list of administration statements and how to run them so a failure leaves nothing half done.

use crate::domain::DriverError;
use crate::drivers::Session;

use super::rows::CollectRows;

/// The statements of one change, and how to run them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminScript {
    pub statements: Vec<String>,
    /// Run them in one transaction: PostgreSQL rolls back even a new role when a grant fails. MySQL commits
    /// each statement on its own, and PostgreSQL's `CREATE DATABASE` cannot run inside a transaction.
    pub transactional: bool,
    /// What undoes the first statement when a later one fails outside a transaction (drops the new user).
    pub undo: Option<String>,
}

impl AdminScript {
    /// One statement that needs no transaction.
    pub fn single(statement: String) -> Self {
        Self {
            statements: vec![statement],
            transactional: false,
            undo: None,
        }
    }
}

/// Runs `script` on `session`, which the caller holds exclusively. A failure leaves nothing behind: the
/// transaction rolls back, or the statement `undo` names reverts the first one.
pub async fn run_script(session: &dyn Session, script: &AdminScript) -> Result<(), DriverError> {
    if script.transactional {
        run(session, "BEGIN").await?;
    }
    for (index, statement) in script.statements.iter().enumerate() {
        let Err(error) = run(session, statement).await else {
            continue;
        };
        if script.transactional {
            undo(session, "ROLLBACK").await;
        } else if let Some(statement) = script.undo.as_deref().filter(|_| index > 0) {
            undo(session, statement).await;
        }
        return Err(error);
    }
    if script.transactional
        && let Err(error) = run(session, "COMMIT").await
    {
        undo(session, "ROLLBACK").await;
        return Err(error);
    }
    Ok(())
}

async fn run(session: &dyn Session, sql: &str) -> Result<(), DriverError> {
    session.execute(sql, &[], &CollectRows::default()).await?;
    Ok(())
}

/// The original error is what the user needs to see, so a failed undo is only logged.
async fn undo(session: &dyn Session, statement: &str) {
    if let Err(error) = run(session, statement).await {
        log::error!("could not undo an administration change that failed halfway: {error}");
    }
}
