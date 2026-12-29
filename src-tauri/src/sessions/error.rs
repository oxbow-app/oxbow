//! Why a session use case failed.

use crate::connections::ConnectionServiceError;
use crate::domain::DriverError;
use crate::sql::{MissingParameter, ReadOnlyRefusal};
use crate::tunnel::TunnelError;

use super::transaction::TransactionRefusal;

/// A session's connection was lost under a statement, or with a transaction open. The statement is never
/// re-run on its own: the user decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionReset {
    /// The statement had been sent when the connection dropped: it may or may not have run.
    pub statement_may_have_run: bool,
    /// A transaction may have been open; the server rolled it back.
    pub transaction_lost: bool,
    /// Why reconnecting failed, or `None` when the session is connected again.
    pub reconnect_error: Option<String>,
    /// What the driver said about the loss.
    pub cause: String,
}

impl std::fmt::Display for ConnectionReset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "The connection to the server was lost ({}).", self.cause)?;
        if self.statement_may_have_run {
            write!(f, " The statement may or may not have run.")?;
        }
        if self.transaction_lost {
            write!(f, " The open transaction was rolled back.")?;
        }
        match &self.reconnect_error {
            None if self.statement_may_have_run => {
                write!(f, " Reconnected: run it again if needed.")
            }
            None => write!(f, " Reconnected: run the statement again."),
            Some(error) => write!(
                f,
                " Reconnecting failed ({error}); the next statement tries again."
            ),
        }
    }
}

/// Why a session use case failed.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// No open session has this id (never opened, closed, or its connection was deleted).
    #[error("session {session_id} is not open")]
    SessionNotFound { session_id: String },
    /// No saved connection has this id.
    #[error("connection {connection_id} is not saved")]
    ConnectionNotFound { connection_id: String },
    /// No stored result has this id (released, or its session closed).
    #[error("result {result_id} is not available")]
    ResultNotFound { result_id: String },
    #[error("{0}")]
    ConnectionReset(ConnectionReset),
    #[error(transparent)]
    Connection(#[from] ConnectionServiceError),
    #[error(transparent)]
    Driver(#[from] DriverError),
    /// The SSH tunnel of the connection could not be opened.
    #[error(transparent)]
    Tunnel(#[from] TunnelError),
    /// The connection is read only and the statement would change something; nothing was sent.
    #[error("the connection is read only: {0}")]
    ReadOnly(ReadOnlyRefusal),
    /// The statement uses a query parameter that was given no value; nothing was sent.
    #[error(transparent)]
    MissingParameter(#[from] MissingParameter),
    /// The open transaction stops the statement or the work from running; nothing was sent.
    #[error(transparent)]
    Transaction(#[from] TransactionRefusal),
}
