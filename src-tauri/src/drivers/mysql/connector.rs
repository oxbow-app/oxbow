use std::net::SocketAddr;
use std::time::Duration;

use async_trait::async_trait;
use mysql_async::{Conn, Opts, OptsBuilder, SslOpts};

use crate::domain::{ConnectionConfig, DriverError, EngineKind, TlsMode, UnreachableReason};
use crate::drivers::{Connector, KEEPALIVE_IDLE, Session};

use super::errors::{self, Phase};
use super::session::MySqlSession;
use super::tls;

/// Sent as the `program_name` connection attribute, which `performance_schema.session_connect_attrs` and
/// monitoring tools show next to the connection. Only plain connections carry it: over TLS mysql_async announces
/// the attributes after the TLS switch, but the server keeps the capabilities of the TLS request and drops them.
const PROGRAM_NAME: &str = "Oxbow";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Opens MySQL sessions with mysql_async. TLS follows `ConnectionConfig::tls` (see `tls.rs`).
///
/// MariaDB speaks the same protocol, so one driver serves both: the connector only knows which engine it
/// registers as.
#[derive(Debug, Clone, Copy)]
pub struct MySqlConnector {
    engine: EngineKind,
}

impl Default for MySqlConnector {
    fn default() -> Self {
        Self::new()
    }
}

impl MySqlConnector {
    /// The connector for MySQL; it holds no connection state, every `connect` builds its own options.
    pub fn new() -> Self {
        Self {
            engine: EngineKind::MySql,
        }
    }

    /// The same driver, registered for MariaDB.
    pub fn mariadb() -> Self {
        Self {
            engine: EngineKind::MariaDb,
        }
    }
}

#[async_trait]
impl Connector for MySqlConnector {
    fn engine(&self) -> EngineKind {
        self.engine
    }

    async fn connect_via(
        &self,
        config: &ConnectionConfig,
        password: Option<&str>,
        via: Option<SocketAddr>,
    ) -> Result<Box<dyn Session>, DriverError> {
        let redact = |error| errors::redact(error, password.unwrap_or_default());
        install_crypto_provider();
        let ssl_opts = tls::ssl_opts(config)?;
        let opts = native_opts(config, password, ssl_opts, via);
        match open(opts.clone()).await {
            Ok(conn) => Ok(Box::new(MySqlSession::new(conn, opts).await)),
            // Like `--ssl-mode=PREFERRED`: a server without TLS, or a failed handshake, falls back to plain TCP.
            Err(DriverError::Tls { .. }) if config.tls == TlsMode::Prefer => {
                let plain = native_opts(config, password, None, via);
                let conn = open(plain.clone()).await.map_err(redact)?;
                Ok(Box::new(MySqlSession::new(conn, plain).await))
            }
            Err(error) => Err(redact(error)),
        }
    }
}

/// mysql_async builds its rustls configuration with the process-wide default crypto provider. rustls picks
/// it from its crate features while only ring is enabled, but panics if another dependency ever enables
/// aws-lc-rs too; installing ring explicitly keeps that working. An `Err` only means a provider is already
/// installed, which is fine.
fn install_crypto_provider() {
    let _already_installed = rustls::crypto::ring::default_provider().install_default();
}

/// The mysql_async options for a saved connection. `Opts`' `Debug` prints the password, so these options
/// are never logged. Without a database, the session has no default database (`USE` or qualified names).
///
/// With `via` (an SSH tunnel's local end), the socket goes there and TLS is told the saved host name, so
/// the certificate is still checked against the real server. The options keep pointing at `via`, so the
/// session's second connection for `KILL QUERY` goes through the tunnel too.
fn native_opts(
    config: &ConnectionConfig,
    password: Option<&str>,
    ssl_opts: Option<SslOpts>,
    via: Option<SocketAddr>,
) -> Opts {
    let (host, port, ssl_opts) = match via {
        Some(via) => (
            via.ip().to_string(),
            via.port(),
            ssl_opts.map(|opts| opts.with_danger_tls_hostname_override(Some(config.host.clone()))),
        ),
        None => (config.host.clone(), config.port, ssl_opts),
    };
    // Every connection made from these options runs it first, the reconnects and the one for `KILL QUERY`
    // too, so a read-only connection never has a writable session.
    let init: Vec<&str> = if config.read_only {
        vec!["SET SESSION TRANSACTION READ ONLY"]
    } else {
        Vec::new()
    };
    OptsBuilder::default()
        .init(init)
        .ip_or_hostname(host)
        .tcp_port(port)
        .user(Some(config.user.clone()))
        .pass(password.map(ToOwned::to_owned))
        .db_name(config.database.clone())
        .ssl_opts(ssl_opts)
        // On loopback addresses mysql_async would otherwise reconnect through the server's Unix socket,
        // which skips TLS and points into the container when the server runs in Docker.
        .prefer_socket(false)
        // mysql_async only sets the idle time; probe interval and count stay the OS's.
        .tcp_keepalive(Some(KEEPALIVE_IDLE))
        // Count the rows an UPDATE matched, not the ones it changed: a grid edit that keeps a value as it
        // was must still report its row, or `apply_edits` rolls it back (JDBC's default too).
        .client_found_rows(true)
        .connect_attribute("program_name", PROGRAM_NAME)
        .into()
}

/// Opens one connection, giving up after `CONNECT_TIMEOUT` (mysql_async has no connect timeout of its own).
pub(super) async fn open(opts: Opts) -> Result<Conn, DriverError> {
    match tokio::time::timeout(CONNECT_TIMEOUT, Conn::new(opts)).await {
        Ok(result) => result.map_err(|error| errors::map_error(&error, Phase::Connect)),
        Err(_elapsed) => Err(DriverError::Unreachable {
            message: format!(
                "no answer from the server within {} seconds",
                CONNECT_TIMEOUT.as_secs()
            ),
            reason: UnreachableReason::TimedOut,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::{MySqlConnector, PROGRAM_NAME, native_opts};
    use crate::domain::{ConnectionConfig, DriverError, EngineKind, TlsMode, UnreachableReason};
    use crate::drivers::Connector;

    fn saved(database: Option<&str>) -> ConnectionConfig {
        ConnectionConfig {
            id: "my-1".into(),
            name: "Local".into(),
            engine: EngineKind::MySql,
            host: "db.example.com".into(),
            port: 3307,
            user: "oxbow".into(),
            database: database.map(ToOwned::to_owned),
            tls: TlsMode::Disable,
            ca_file: None,
            client_certificate: None,
            secret_ref: Some("keychain:my-1".into()),
            ssh: None,
            query_timeout_seconds: None,
            read_only: false,
        }
    }

    #[test]
    fn reports_the_mysql_engine() {
        assert_eq!(MySqlConnector::new().engine(), EngineKind::MySql);
    }

    #[test]
    fn builds_the_native_options_from_the_saved_connection() {
        let opts = native_opts(&saved(Some("app")), Some("secret"), None, None);

        assert_eq!(opts.ip_or_hostname(), "db.example.com");
        assert_eq!(opts.tcp_port(), 3307);
        assert_eq!(opts.user(), Some("oxbow"));
        assert_eq!(opts.pass(), Some("secret"));
        assert_eq!(opts.db_name(), Some("app"));
        assert!(opts.ssl_opts().is_none());
        assert!(!opts.prefer_socket());
        assert_eq!(opts.tcp_keepalive(), Some(crate::drivers::KEEPALIVE_IDLE));
        assert!(opts.client_found_rows());
        assert_eq!(
            opts.connect_attributes()
                .and_then(|attributes| attributes.get("program_name"))
                .map(String::as_str),
            Some(PROGRAM_NAME)
        );
    }

    #[test]
    fn through_a_tunnel_dials_the_local_end_but_keeps_the_host_for_tls() {
        let via = "127.0.0.1:40124".parse().unwrap();
        let ssl_opts = Some(mysql_async::SslOpts::default());

        let opts = native_opts(&saved(None), None, ssl_opts, Some(via));

        assert_eq!(opts.ip_or_hostname(), "127.0.0.1");
        assert_eq!(opts.tcp_port(), 40124);
        assert_eq!(
            opts.ssl_opts().and_then(|ssl| ssl.tls_hostname_override()),
            Some("db.example.com")
        );
    }

    #[test]
    fn leaves_database_and_password_unset_when_absent() {
        let opts = native_opts(&saved(None), None, None, None);

        assert_eq!(opts.db_name(), None);
        assert_eq!(opts.pass(), None);
    }

    #[tokio::test]
    async fn connecting_to_a_closed_port_is_unreachable() {
        let mut config = saved(None);
        config.host = "127.0.0.1".into();
        config.port = 1;

        let error = MySqlConnector::new()
            .connect(&config, Some("hunter2"))
            .await
            .err();

        assert!(
            matches!(&error, Some(DriverError::Unreachable { message, reason: UnreachableReason::Refused }) if !message.contains("hunter2")),
            "unexpected result: {error:?}"
        );
    }

    #[tokio::test]
    async fn connecting_to_a_host_that_does_not_resolve_is_host_not_found() {
        let mut config = saved(None);
        config.host = "no-such-host.invalid".into();

        let error = MySqlConnector::new().connect(&config, None).await.err();

        assert!(
            matches!(
                &error,
                Some(DriverError::Unreachable {
                    reason: UnreachableReason::HostNotFound,
                    ..
                })
            ),
            "unexpected result: {error:?}"
        );
    }

    #[tokio::test]
    async fn verify_ca_without_a_ca_file_fails_before_connecting() {
        let mut config = saved(None);
        config.tls = TlsMode::VerifyCa;

        let error = MySqlConnector::new().connect(&config, None).await.err();

        assert!(matches!(error, Some(DriverError::Tls { .. })), "{error:?}");
    }
}
