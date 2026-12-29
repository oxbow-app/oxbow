use serde::Serialize;

use super::EngineKind;

/// Errors every driver maps its native errors to. The variant is the contract; the message is for people.
///
/// Messages must never contain passwords or full connection strings.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DriverError {
    #[error("{engine:?} is not supported yet")]
    UnsupportedEngine { engine: EngineKind },
    #[error("could not reach the server: {message}")]
    Unreachable {
        message: String,
        reason: UnreachableReason,
    },
    #[error("the server rejected the credentials: {message}")]
    AuthenticationFailed { message: String },
    /// The server knows the user but does not let it in: not from this host, not into this database, or not
    /// without TLS. Retyping the password would not help, so it is apart from `AuthenticationFailed`.
    #[error("the server refused the connection: {message}")]
    AccessDenied { message: String },
    /// The server asks for a sign-in method the driver does not support.
    #[error("the server asks for an unsupported sign-in method: {message}")]
    UnsupportedAuthentication { message: String },
    /// The database the connection names does not exist: no such database on the server, or no such file.
    #[error("the database does not exist: {message}")]
    DatabaseNotFound { message: String },
    #[error("TLS could not be negotiated: {message}")]
    Tls { message: String },
    /// The client certificate or its key could not be used: a missing or unreadable file, an encrypted or
    /// mismatched key, or a server that refused the certificate.
    #[error("the client certificate could not be used: {message}")]
    ClientCertificate { message: String },
    /// The server ran the statement and reported an error (syntax, constraint, permission, ...).
    #[error("{message}")]
    Query {
        message: String,
        code: Option<String>,
    },
    #[error("the query was cancelled")]
    Cancelled,
    /// The statement ran longer than the connection's query timeout and was stopped on the server. Apart
    /// from `Cancelled` (the user asked for that one).
    #[error("query timed out after {seconds} s")]
    TimedOut { seconds: u64 },
    /// The connection dropped while in use.
    #[error("the connection was lost: {message}")]
    ConnectionLost { message: String },
    /// The frontend stopped listening for result batches.
    #[error("the result stream was closed")]
    SinkClosed,
}

/// Why a server could not be reached, so the message can say what to check: each has a different fix.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UnreachableReason {
    /// The host name does not resolve: a typo, or no network.
    HostNotFound,
    /// The host answered that nothing listens on the port: a wrong port, or the database is not running.
    Refused,
    /// Nothing answered in time: a firewall, a VPN, or a host that is not the server.
    TimedOut,
    /// Any other failure, such as a server too busy to accept the connection.
    #[default]
    Other,
}
