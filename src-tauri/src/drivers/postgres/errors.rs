//! tokio-postgres errors to `DriverError`.
//!
//! tokio-postgres does not expose its error kind, only `Display` (which prints just the kind, for example
//! `error performing TLS handshake`), `source()` and the server's `DbError`. The facts are extracted into
//! `ErrorFacts` first so the classification is a pure function with unit tests. The kind labels below are
//! those of tokio-postgres 0.7; re-check them when upgrading.

use std::error::Error as _;
use std::io;

use tokio_postgres::error::DbError;

use crate::domain::{DriverError, UnreachableReason};
use crate::drivers::client_certificate;
use crate::drivers::network_failure::unreachable_reason;

const KIND_TLS: &str = "error performing TLS handshake";
const KIND_CONNECT: &str = "error connecting to server";
const KIND_TIMEOUT: &str = "timeout waiting for server";
const KIND_AUTHENTICATION: &str = "authentication error";
const KIND_CLOSED: &str = "connection closed";
const KIND_IO: &str = "error communicating with the server";

const SQLSTATE_INVALID_PASSWORD: &str = "28P01";
/// `invalid_authorization_specification`: no `pg_hba.conf` entry for this host, user, database or TLS mode,
/// or (under trust authentication) a role that does not exist.
const SQLSTATE_INVALID_AUTHORIZATION: &str = "28000";
const SQLSTATE_INVALID_CATALOG_NAME: &str = "3D000";
const SQLSTATE_QUERY_CANCELED: &str = "57014";
/// `admin_shutdown`, `crash_shutdown`, `cannot_connect_now`.
const SQLSTATES_SERVER_GOING_AWAY: [&str; 3] = ["57P01", "57P02", "57P03"];
const SQLSTATE_CLASS_CONNECTION: &str = "08";

/// Where the error happened. The same I/O failure means "unreachable" while connecting and "lost" later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Connect,
    Session,
}

/// Maps a native error. Messages come from the server or the network stack and never contain the password
/// (tokio-postgres never echoes it); the connector still redacts it as a second line of defense.
pub(super) fn map_error(error: &tokio_postgres::Error, phase: Phase) -> DriverError {
    classify(&ErrorFacts::from_native(error), phase)
}

/// What the classification needs from a native error.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ErrorFacts {
    /// tokio-postgres' kind, as its `Display` prints it.
    kind: String,
    /// The `source()` text, when there is one and it is not a server error.
    cause: Option<String>,
    sqlstate: Option<String>,
    /// The server's message with its detail and hint, for server errors.
    server_message: Option<String>,
    /// Why the network failed, when the cause is an operating system error.
    reason: UnreachableReason,
}

impl ErrorFacts {
    fn from_native(error: &tokio_postgres::Error) -> Self {
        let Some(db_error) = error.as_db_error() else {
            let source = error.source();
            return Self {
                kind: error.to_string(),
                cause: source.map(ToString::to_string),
                reason: source
                    .and_then(|source| source.downcast_ref::<io::Error>())
                    .map_or(UnreachableReason::Other, unreachable_reason),
                ..Self::default()
            };
        };
        Self {
            kind: error.to_string(),
            cause: None,
            sqlstate: Some(db_error.code().code().to_owned()),
            server_message: Some(server_message(db_error)),
            reason: UnreachableReason::Other,
        }
    }

    /// The kind followed by its cause: `error connecting to server: Connection refused (os error 61)`.
    fn describe(&self) -> String {
        match &self.cause {
            Some(cause) => format!("{}: {cause}", self.kind),
            None => self.kind.clone(),
        }
    }
}

fn server_message(error: &DbError) -> String {
    let mut message = error.message().to_owned();
    if let Some(detail) = error.detail() {
        message.push_str("\nDetail: ");
        message.push_str(detail);
    }
    if let Some(hint) = error.hint() {
        message.push_str("\nHint: ");
        message.push_str(hint);
    }
    message
}

fn classify(facts: &ErrorFacts, phase: Phase) -> DriverError {
    if let Some(sqlstate) = facts.sqlstate.as_deref() {
        return classify_server_error(sqlstate, facts, phase);
    }
    let message = facts.describe();
    // Under TLS 1.3 the server checks the client certificate after the handshake, so its refusal arrives as
    // an alert on the first read: an I/O error that would otherwise read as "unreachable".
    if phase == Phase::Connect
        && let Some(rejected) = client_certificate::rejected_by_server(&message)
    {
        return rejected;
    }
    match facts.kind.as_str() {
        KIND_TLS => DriverError::Tls { message },
        KIND_AUTHENTICATION => DriverError::AuthenticationFailed { message },
        KIND_CONNECT => DriverError::Unreachable {
            message,
            reason: facts.reason,
        },
        KIND_TIMEOUT => DriverError::Unreachable {
            message,
            reason: UnreachableReason::TimedOut,
        },
        KIND_CLOSED | KIND_IO => lost_or_unreachable(message, facts.reason, phase),
        _ => DriverError::Query {
            message,
            code: None,
        },
    }
}

fn classify_server_error(sqlstate: &str, facts: &ErrorFacts, phase: Phase) -> DriverError {
    let message = facts
        .server_message
        .clone()
        .unwrap_or_else(|| facts.describe());
    if sqlstate == SQLSTATE_INVALID_PASSWORD {
        return DriverError::AuthenticationFailed { message };
    }
    if sqlstate == SQLSTATE_INVALID_AUTHORIZATION {
        return refused_authorization(message);
    }
    if sqlstate == SQLSTATE_INVALID_CATALOG_NAME && phase == Phase::Connect {
        return DriverError::DatabaseNotFound { message };
    }
    if sqlstate == SQLSTATE_QUERY_CANCELED {
        return DriverError::Cancelled;
    }
    if sqlstate.starts_with(SQLSTATE_CLASS_CONNECTION)
        || SQLSTATES_SERVER_GOING_AWAY.contains(&sqlstate)
    {
        return lost_or_unreachable(message, UnreachableReason::Other, phase);
    }
    DriverError::Query {
        message,
        code: Some(sqlstate.to_owned()),
    }
}

/// A `pg_hba.conf` rule that asks for a client certificate the connection did not send points at the
/// certificate; any other refusal is about this user, host or database. The server's text is the only thing
/// that tells them apart, so a server whose messages are translated reads as `AccessDenied`.
fn refused_authorization(message: String) -> DriverError {
    if message.contains("certificate") {
        return DriverError::ClientCertificate { message };
    }
    DriverError::AccessDenied { message }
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
    use super::{ErrorFacts, Phase, classify, redact};
    use crate::domain::{DriverError, UnreachableReason};

    fn client_error(kind: &str, cause: Option<&str>) -> ErrorFacts {
        ErrorFacts {
            kind: kind.to_owned(),
            cause: cause.map(ToOwned::to_owned),
            ..ErrorFacts::default()
        }
    }

    fn server_error(sqlstate: &str, message: &str) -> ErrorFacts {
        ErrorFacts {
            kind: "db error".to_owned(),
            sqlstate: Some(sqlstate.to_owned()),
            server_message: Some(message.to_owned()),
            ..ErrorFacts::default()
        }
    }

    fn refused() -> ErrorFacts {
        ErrorFacts {
            reason: UnreachableReason::Refused,
            ..client_error(
                "error connecting to server",
                Some("Connection refused (os error 61)"),
            )
        }
    }

    #[test]
    fn maps_invalid_password_to_authentication_failed() {
        let facts = server_error("28P01", "password authentication failed for user \"oxbow\"");

        assert_eq!(
            classify(&facts, Phase::Connect),
            DriverError::AuthenticationFailed {
                message: "password authentication failed for user \"oxbow\"".into()
            }
        );
    }

    #[test]
    fn a_certificate_alert_while_connecting_is_a_rejected_client_certificate() {
        let facts = client_error(
            "error communicating with the server",
            Some("received fatal alert: UnknownCA"),
        );

        assert!(matches!(
            classify(&facts, Phase::Connect),
            DriverError::ClientCertificate { .. }
        ));
    }

    #[test]
    fn maps_invalid_authorization_to_access_denied() {
        let facts = server_error("28000", "no pg_hba.conf entry");

        assert!(matches!(
            classify(&facts, Phase::Connect),
            DriverError::AccessDenied { .. }
        ));
    }

    #[test]
    fn maps_a_required_client_certificate_to_client_certificate() {
        let facts = server_error("28000", "connection requires a valid client certificate");

        assert!(matches!(
            classify(&facts, Phase::Connect),
            DriverError::ClientCertificate { .. }
        ));
    }

    #[test]
    fn maps_a_missing_database_to_database_not_found_only_while_connecting() {
        let facts = server_error("3D000", "database \"shop\" does not exist");

        assert_eq!(
            classify(&facts, Phase::Connect),
            DriverError::DatabaseNotFound {
                message: "database \"shop\" does not exist".into()
            }
        );
        assert!(matches!(
            classify(&facts, Phase::Session),
            DriverError::Query { code: Some(code), .. } if code == "3D000"
        ));
    }

    #[test]
    fn maps_a_client_side_authentication_error_to_authentication_failed() {
        let facts = client_error("authentication error", Some("password missing"));

        assert_eq!(
            classify(&facts, Phase::Connect),
            DriverError::AuthenticationFailed {
                message: "authentication error: password missing".into()
            }
        );
    }

    #[test]
    fn maps_a_server_error_to_query_with_its_sqlstate() {
        let facts = server_error("42P01", "relation \"nope\" does not exist");

        assert_eq!(
            classify(&facts, Phase::Session),
            DriverError::Query {
                message: "relation \"nope\" does not exist".into(),
                code: Some("42P01".into()),
            }
        );
    }

    #[test]
    fn maps_query_canceled_to_cancelled() {
        let facts = server_error("57014", "canceling statement due to user request");

        assert_eq!(classify(&facts, Phase::Session), DriverError::Cancelled);
    }

    #[test]
    fn maps_a_server_shutdown_to_connection_lost_during_a_session() {
        let facts = server_error(
            "57P01",
            "terminating connection due to administrator command",
        );

        assert!(matches!(
            classify(&facts, Phase::Session),
            DriverError::ConnectionLost { .. }
        ));
    }

    #[test]
    fn maps_a_server_that_is_starting_up_to_unreachable_while_connecting() {
        let facts = server_error("57P03", "the database system is starting up");

        assert!(matches!(
            classify(&facts, Phase::Connect),
            DriverError::Unreachable { .. }
        ));
    }

    #[test]
    fn maps_a_refused_connection_to_unreachable_with_its_reason() {
        assert_eq!(
            classify(&refused(), Phase::Connect),
            DriverError::Unreachable {
                message: "error connecting to server: Connection refused (os error 61)".into(),
                reason: UnreachableReason::Refused,
            }
        );
    }

    #[test]
    fn maps_a_timeout_waiting_for_the_server_to_timed_out() {
        let facts = client_error("timeout waiting for server", None);

        assert!(matches!(
            classify(&facts, Phase::Connect),
            DriverError::Unreachable {
                reason: UnreachableReason::TimedOut,
                ..
            }
        ));
    }

    #[test]
    fn maps_a_tls_failure_to_tls() {
        let facts = client_error(
            "error performing TLS handshake",
            Some("server does not support TLS"),
        );

        assert_eq!(
            classify(&facts, Phase::Connect),
            DriverError::Tls {
                message: "error performing TLS handshake: server does not support TLS".into()
            }
        );
    }

    #[test]
    fn maps_a_closed_connection_to_connection_lost_during_a_session() {
        let facts = client_error("connection closed", None);

        assert_eq!(
            classify(&facts, Phase::Session),
            DriverError::ConnectionLost {
                message: "connection closed".into()
            }
        );
    }

    #[test]
    fn maps_an_io_error_while_connecting_to_unreachable() {
        let facts = client_error("error communicating with the server", Some("broken pipe"));

        assert!(matches!(
            classify(&facts, Phase::Connect),
            DriverError::Unreachable { .. }
        ));
    }

    #[test]
    fn maps_other_client_errors_to_query_without_code() {
        let facts = client_error("expected 1 parameters but got 0", None);

        assert_eq!(
            classify(&facts, Phase::Session),
            DriverError::Query {
                message: "expected 1 parameters but got 0".into(),
                code: None,
            }
        );
    }

    #[test]
    fn redacts_the_secret_from_the_message() {
        let error = DriverError::Unreachable {
            message: "bad host hunter2 hunter2".into(),
            reason: UnreachableReason::Other,
        };

        assert_eq!(
            redact(error, "hunter2"),
            DriverError::Unreachable {
                message: "bad host ••• •••".into(),
                reason: UnreachableReason::Other,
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
