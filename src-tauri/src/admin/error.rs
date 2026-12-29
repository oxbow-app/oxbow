use serde::Serialize;

use crate::domain::DriverError;
use crate::sessions::SessionError;

/// Why Oxbow refused an administration request before sending anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
pub enum AdminRefusal {
    /// The engine has no server to administer (SQLite opens a file).
    #[error("the engine has no server sessions, databases or users to administer")]
    NoServer,
    /// A new user's name needs quoting rules of its own: up to 32 letters, digits and underscores, starting
    /// with a letter or an underscore.
    #[error("the user name is not valid")]
    InvalidUserName,
    /// A database name is empty or longer than the engine allows.
    #[error("the database name is not valid")]
    InvalidDatabaseName,
    /// A MySQL host is empty or too long.
    #[error("the host is not valid")]
    InvalidHost,
    #[error("the password is empty")]
    EmptyPassword,
    /// No privileges, or one that is not a privilege name (upper-case words).
    #[error("the privileges are not valid")]
    InvalidPrivileges,
    /// The engine has no privileges on that kind of scope (MySQL schemas, PostgreSQL `*.*`).
    #[error("the engine has no privileges on that scope")]
    UnsupportedScope,
    #[error("the engine has no such encoding")]
    UnknownEncoding,
    /// A name, schema or table in the scope is empty.
    #[error("the scope names no object")]
    EmptyScope,
    /// The session is in that database.
    #[error("the database is the one in use")]
    CurrentDatabase,
    /// The server's own databases (`mysql`, `information_schema`) are not dropped from Oxbow.
    #[error("the database belongs to the server")]
    SystemDatabase,
    /// The session had already ended.
    #[error("the session has already ended")]
    ProcessEnded,
}

/// Why an administration use case failed.
#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    #[error(transparent)]
    Refused(#[from] AdminRefusal),
    /// The connection is read only and the request would change the server; nothing was sent.
    #[error("the connection is read only")]
    ReadOnly,
    #[error(transparent)]
    Session(#[from] SessionError),
    #[error(transparent)]
    Driver(#[from] DriverError),
}
