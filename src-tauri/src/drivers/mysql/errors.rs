//! mysql_async errors to `DriverError`.
//!
//! The facts needed for the classification are extracted into `ErrorFacts` first, so the classification is
//! a pure function with unit tests.

use mysql_async::{DriverError as NativeDriverError, Error, IoError};

use crate::domain::{DriverError, UnreachableReason};
use crate::drivers::client_certificate;
use crate::drivers::network_failure::unreachable_reason;

/// `ER_DBACCESS_DENIED_ERROR`: the user may not use the database it connects to.
const ER_DBACCESS_DENIED: u16 = 1044;
/// `ER_ACCESS_DENIED_ERROR`: wrong user or password.
const ER_ACCESS_DENIED: u16 = 1045;
/// `ER_BAD_DB_ERROR`: the database does not exist.
const ER_BAD_DB: u16 = 1049;
/// `ER_HOST_NOT_PRIVILEGED`: the user may not connect from this host.
const ER_HOST_NOT_PRIVILEGED: u16 = 1130;
/// `ER_NOT_SUPPORTED_AUTH_MODE`.
const ER_NOT_SUPPORTED_AUTH_MODE: u16 = 1251;
/// `ER_QUERY_INTERRUPTED`: the statement was stopped by `KILL QUERY`.
pub(super) const ER_QUERY_INTERRUPTED: u16 = 1317;
/// `ER_QUERY_TIMEOUT`: the statement ran past `max_execution_time`. Mapped like an interruption; the session
/// tells a timeout from a cancel (see `drivers/timeout.rs`).
const ER_QUERY_TIMEOUT: u16 = 3024;
/// `ER_STATEMENT_TIMEOUT`: MariaDB's, for a statement that ran past `max_statement_time`. Mapped like
/// `ER_QUERY_TIMEOUT`.
const ER_STATEMENT_TIMEOUT: u16 = 1969;
/// `ER_SECURE_TRANSPORT_REQUIRED`: the server only accepts TLS (`require_secure_transport`).
const ER_SECURE_TRANSPORT_REQUIRED: u16 = 3159;
/// Too many connections, host blocked after errors, server shutting down, connection killed.
const SERVER_GOING_AWAY: [u16; 4] = [1040, 1129, 1053, 1927];

/// Where the error happened. The same I/O failure means "unreachable" while connecting and "lost" later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Connect,
    Session,
}

/// Maps a native error. Messages come from the server, the network stack or mysql_async and never contain
/// the password (mysql_async does not echo it); the connector still redacts it as a second line of defense.
pub(super) fn map_error(error: &Error, phase: Phase) -> DriverError {
    classify(&ErrorFacts::from_native(error), phase)
}

/// Whether the server stopped the statement because of `KILL QUERY`.
pub(super) fn is_interrupted(error: &Error) -> bool {
    matches!(error, Error::Server(server) if server.code == ER_QUERY_INTERRUPTED)
}

/// What kind of failure, as far as the classification cares.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Source {
    Server {
        code: u16,
        sqlstate: String,
    },
    Tls,
    /// The server does not offer TLS but the client asked for it.
    TlsNotOffered,
    /// A network failure, with what it says about why the server could not be reached.
    Io(UnreachableReason),
    Closed,
    Authentication,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ErrorFacts {
    source: Source,
    message: String,
}

impl ErrorFacts {
    fn from_native(error: &Error) -> Self {
        let (source, message) = match error {
            Error::Server(server) => (
                Source::Server {
                    code: server.code,
                    sqlstate: server.state.clone(),
                },
                server.message.clone(),
            ),
            Error::Io(IoError::Tls(tls)) => (Source::Tls, tls.to_string()),
            Error::Io(IoError::Io(io)) => (io_source(io), io.to_string()),
            Error::Driver(driver) => (driver_source(driver), driver.to_string()),
            Error::Other(other) => (Source::Other, other.to_string()),
            Error::Url(url) => (Source::Other, url.to_string()),
        };
        Self { source, message }
    }
}

/// tokio-rustls reports a failed handshake (an untrusted certificate, a name mismatch) as an I/O error that
/// wraps the rustls error, so it is told apart from a network failure by that inner error.
fn io_source(error: &std::io::Error) -> Source {
    let is_tls = error
        .get_ref()
        .is_some_and(|inner| inner.is::<rustls::Error>());
    if is_tls {
        Source::Tls
    } else {
        Source::Io(unreachable_reason(error))
    }
}

fn driver_source(error: &NativeDriverError) -> Source {
    match error {
        NativeDriverError::NoClientSslFlagFromServer => Source::TlsNotOffered,
        NativeDriverError::ConnectionClosed
        | NativeDriverError::PacketOutOfOrder
        | NativeDriverError::UnexpectedPacket { .. } => Source::Closed,
        NativeDriverError::UnknownAuthPlugin { .. }
        | NativeDriverError::MysqlOldPasswordDisabled
        | NativeDriverError::CleartextPluginDisabled => Source::Authentication,
        _ => Source::Other,
    }
}

fn classify(facts: &ErrorFacts, phase: Phase) -> DriverError {
    let message = facts.message.clone();
    // The server's refusal of the client certificate is a TLS alert: during the handshake under TLS 1.2, on
    // the first read under TLS 1.3.
    if phase == Phase::Connect
        && matches!(facts.source, Source::Tls | Source::Io(_) | Source::Closed)
        && let Some(rejected) = client_certificate::rejected_by_server(&message)
    {
        return rejected;
    }
    match &facts.source {
        Source::Server { code, sqlstate } => classify_server_error(*code, sqlstate, message, phase),
        Source::Tls => DriverError::Tls { message },
        Source::TlsNotOffered => DriverError::Tls {
            message: "the server does not support TLS".into(),
        },
        Source::Authentication => DriverError::UnsupportedAuthentication { message },
        Source::Io(reason) => lost_or_unreachable(message, *reason, phase),
        Source::Closed => lost_or_unreachable(message, UnreachableReason::Other, phase),
        Source::Other => DriverError::Query {
            message,
            code: None,
        },
    }
}

fn classify_server_error(code: u16, sqlstate: &str, message: String, phase: Phase) -> DriverError {
    match code {
        ER_ACCESS_DENIED => DriverError::AuthenticationFailed { message },
        ER_HOST_NOT_PRIVILEGED => DriverError::AccessDenied { message },
        ER_NOT_SUPPORTED_AUTH_MODE => DriverError::UnsupportedAuthentication { message },
        ER_DBACCESS_DENIED if phase == Phase::Connect => DriverError::AccessDenied { message },
        ER_BAD_DB if phase == Phase::Connect => DriverError::DatabaseNotFound { message },
        ER_QUERY_INTERRUPTED | ER_QUERY_TIMEOUT | ER_STATEMENT_TIMEOUT => DriverError::Cancelled,
        ER_SECURE_TRANSPORT_REQUIRED => DriverError::Tls { message },
        code if SERVER_GOING_AWAY.contains(&code) => {
            lost_or_unreachable(message, UnreachableReason::Other, phase)
        }
        _ => DriverError::Query {
            message,
            code: Some(sqlstate.to_owned()),
        },
    }
}

fn lost_or_unreachable(message: String, reason: UnreachableReason, phase: Phase) -> DriverError {
    match phase {
        Phase::Connect => DriverError::Unreachable { message, reason },
        Phase::Session => DriverError::ConnectionLost { message },
    }
}

/// Replaces every occurrence of `secret` in the error's message. Empty secrets are left alone.
pub(super) fn redact(error: DriverError, secret: &str) -> DriverError {
    if secret.is_empty() {
        return error;
    }
    let scrub = |message: String| message.replace(secret, "•••");
    match error {
        DriverError::Unreachable { message, reason } => DriverError::Unreachable {
            message: scrub(message),
            reason,
        },
        DriverError::AuthenticationFailed { message } => DriverError::AuthenticationFailed {
            message: scrub(message),
        },
        DriverError::AccessDenied { message } => DriverError::AccessDenied {
            message: scrub(message),
        },
        DriverError::UnsupportedAuthentication { message } => {
            DriverError::UnsupportedAuthentication {
                message: scrub(message),
            }
        }
        DriverError::DatabaseNotFound { message } => DriverError::DatabaseNotFound {
            message: scrub(message),
        },
        DriverError::Tls { message } => DriverError::Tls {
            message: scrub(message),
        },
        DriverError::ClientCertificate { message } => DriverError::ClientCertificate {
            message: scrub(message),
        },
        DriverError::Query { message, code } => DriverError::Query {
            message: scrub(message),
            code,
        },
        DriverError::ConnectionLost { message } => DriverError::ConnectionLost {
            message: scrub(message),
        },
        DriverError::UnsupportedEngine { .. }
        | DriverError::Cancelled
        | DriverError::TimedOut { .. }
        | DriverError::SinkClosed => error,
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use mysql_async::{DriverError as NativeDriverError, Error, IoError, ServerError};
    use rustls::CertificateError;

    use super::{ErrorFacts, Phase, Source, classify, is_interrupted, map_error, redact};
    use crate::domain::{DriverError, UnreachableReason};

    #[test]
    fn maps_a_rejected_certificate_wrapped_in_an_io_error_to_tls() {
        let rustls_error = rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer);
        let error = Error::Io(IoError::Io(io::Error::new(
            io::ErrorKind::InvalidData,
            rustls_error,
        )));

        assert_eq!(
            map_error(&error, Phase::Connect),
            DriverError::Tls {
                message: "invalid peer certificate: UnknownIssuer".into()
            }
        );
    }

    #[test]
    fn maps_a_plain_io_error_to_unreachable_while_connecting() {
        let error = Error::Io(IoError::Io(io::Error::new(
            io::ErrorKind::ConnectionRefused,
            "Connection refused",
        )));

        assert!(matches!(
            map_error(&error, Phase::Connect),
            DriverError::Unreachable {
                reason: UnreachableReason::Refused,
                ..
            }
        ));
    }

    fn server(code: u16, sqlstate: &str, message: &str) -> ErrorFacts {
        ErrorFacts {
            source: Source::Server {
                code,
                sqlstate: sqlstate.to_owned(),
            },
            message: message.to_owned(),
        }
    }

    fn client(source: Source, message: &str) -> ErrorFacts {
        ErrorFacts {
            source,
            message: message.to_owned(),
        }
    }

    fn native_server_error(code: u16) -> Error {
        Error::Server(ServerError {
            code,
            message: "Query execution was interrupted".into(),
            state: "70100".into(),
        })
    }

    #[test]
    fn maps_access_denied_to_authentication_failed() {
        let facts = server(1045, "28000", "Access denied for user 'oxbow'@'172.17.0.1'");

        assert_eq!(
            classify(&facts, Phase::Connect),
            DriverError::AuthenticationFailed {
                message: "Access denied for user 'oxbow'@'172.17.0.1'".into()
            }
        );
    }

    #[test]
    fn maps_a_host_that_may_not_connect_to_access_denied() {
        let facts = server(1130, "HY000", "Host 'x' is not allowed to connect");

        assert!(matches!(
            classify(&facts, Phase::Connect),
            DriverError::AccessDenied { .. }
        ));
    }

    #[test]
    fn maps_an_unsupported_auth_mode_to_unsupported_authentication() {
        let facts = server(
            1251,
            "08004",
            "Client does not support authentication protocol",
        );

        assert!(matches!(
            classify(&facts, Phase::Connect),
            DriverError::UnsupportedAuthentication { .. }
        ));
    }

    #[test]
    fn maps_an_unknown_database_to_database_not_found_only_while_connecting() {
        let facts = server(1049, "42000", "Unknown database 'shop'");

        assert_eq!(
            classify(&facts, Phase::Connect),
            DriverError::DatabaseNotFound {
                message: "Unknown database 'shop'".into()
            }
        );
        assert!(matches!(
            classify(&facts, Phase::Session),
            DriverError::Query { code: Some(code), .. } if code == "42000"
        ));
    }

    #[test]
    fn maps_database_access_denied_to_access_denied_only_while_connecting() {
        let facts = server(1044, "42000", "Access denied for user to database 'secret'");

        assert!(matches!(
            classify(&facts, Phase::Connect),
            DriverError::AccessDenied { .. }
        ));
        assert!(matches!(
            classify(&facts, Phase::Session),
            DriverError::Query { code: Some(code), .. } if code == "42000"
        ));
    }

    #[test]
    fn maps_query_interrupted_to_cancelled() {
        let facts = server(1317, "70100", "Query execution was interrupted");

        assert_eq!(classify(&facts, Phase::Session), DriverError::Cancelled);
    }

    #[test]
    fn maps_both_server_timeouts_like_an_interruption() {
        let mysql = server(3024, "HY000", "maximum statement execution time exceeded");
        let mariadb = server(
            1969,
            "70100",
            "Query execution was interrupted (max_statement_time exceeded)",
        );

        assert_eq!(classify(&mysql, Phase::Session), DriverError::Cancelled);
        assert_eq!(classify(&mariadb, Phase::Session), DriverError::Cancelled);
    }

    #[test]
    fn recognizes_the_native_interrupted_error() {
        assert!(is_interrupted(&native_server_error(1317)));
        assert!(!is_interrupted(&native_server_error(1146)));
        assert_eq!(
            map_error(&native_server_error(1317), Phase::Session),
            DriverError::Cancelled
        );
    }

    #[test]
    fn maps_a_server_error_to_query_with_its_sqlstate() {
        let facts = server(1146, "42S02", "Table 'oxbow.nope' doesn't exist");

        assert_eq!(
            classify(&facts, Phase::Session),
            DriverError::Query {
                message: "Table 'oxbow.nope' doesn't exist".into(),
                code: Some("42S02".into()),
            }
        );
    }

    #[test]
    fn maps_required_secure_transport_to_tls() {
        let facts = server(
            3159,
            "HY000",
            "Connections using insecure transport are prohibited",
        );

        assert!(matches!(
            classify(&facts, Phase::Connect),
            DriverError::Tls { .. }
        ));
    }

    #[test]
    fn maps_a_server_shutdown_to_connection_lost_during_a_session() {
        let facts = server(1053, "08S01", "Server shutdown in progress");

        assert!(matches!(
            classify(&facts, Phase::Session),
            DriverError::ConnectionLost { .. }
        ));
    }

    #[test]
    fn maps_too_many_connections_to_unreachable_while_connecting() {
        let facts = server(1040, "HY000", "Too many connections");

        assert!(matches!(
            classify(&facts, Phase::Connect),
            DriverError::Unreachable { .. }
        ));
    }

    #[test]
    fn maps_an_io_error_by_phase() {
        let facts = client(
            Source::Io(UnreachableReason::Refused),
            "Connection refused (os error 61)",
        );

        assert_eq!(
            classify(&facts, Phase::Connect),
            DriverError::Unreachable {
                message: "Connection refused (os error 61)".into(),
                reason: UnreachableReason::Refused,
            }
        );
        assert!(matches!(
            classify(&facts, Phase::Session),
            DriverError::ConnectionLost { .. }
        ));
    }

    #[test]
    fn maps_a_tls_failure_to_tls() {
        let facts = client(Source::Tls, "invalid peer certificate: UnknownIssuer");

        assert_eq!(
            classify(&facts, Phase::Connect),
            DriverError::Tls {
                message: "invalid peer certificate: UnknownIssuer".into()
            }
        );
    }

    #[test]
    fn a_certificate_alert_while_connecting_is_a_rejected_client_certificate() {
        for source in [Source::Tls, Source::Io(UnreachableReason::Other)] {
            let facts = client(source.clone(), "received fatal alert: UnknownCA");

            assert!(
                matches!(
                    classify(&facts, Phase::Connect),
                    DriverError::ClientCertificate { .. }
                ),
                "{source:?}"
            );
        }
    }

    #[test]
    fn maps_a_server_without_tls_to_tls() {
        let error = Error::Driver(NativeDriverError::NoClientSslFlagFromServer);

        assert_eq!(
            map_error(&error, Phase::Connect),
            DriverError::Tls {
                message: "the server does not support TLS".into()
            }
        );
    }

    #[test]
    fn maps_a_closed_connection_to_connection_lost_during_a_session() {
        let error = Error::Driver(NativeDriverError::ConnectionClosed);

        assert!(matches!(
            map_error(&error, Phase::Session),
            DriverError::ConnectionLost { .. }
        ));
    }

    #[test]
    fn maps_a_parameter_count_mismatch_to_query_without_code() {
        let error = Error::Driver(NativeDriverError::StmtParamsMismatch {
            required: 1,
            supplied: 0,
        });

        assert_eq!(
            map_error(&error, Phase::Session),
            DriverError::Query {
                message: "Statement takes 1 parameters but 0 was supplied.".into(),
                code: None,
            }
        );
    }

    #[test]
    fn maps_an_unknown_auth_plugin_to_unsupported_authentication() {
        let error = Error::Driver(NativeDriverError::UnknownAuthPlugin {
            name: "auth_gssapi_client".into(),
        });

        assert!(matches!(
            map_error(&error, Phase::Connect),
            DriverError::UnsupportedAuthentication { .. }
        ));
    }

    #[test]
    fn redacts_the_secret_from_the_message() {
        let error = DriverError::AuthenticationFailed {
            message: "bad hunter2 hunter2".into(),
        };

        assert_eq!(
            redact(error, "hunter2"),
            DriverError::AuthenticationFailed {
                message: "bad ••• •••".into()
            }
        );
    }

    #[test]
    fn leaves_messages_alone_when_the_secret_is_empty() {
        let error = DriverError::Tls {
            message: "handshake failed".into(),
        };

        assert_eq!(redact(error.clone(), ""), error);
    }
}
