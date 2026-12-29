use std::future::poll_fn;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio_postgres::config::SslMode;
use tokio_postgres::error::DbError;
use tokio_postgres::{AsyncMessage, Client, Config, NoTls};

use crate::domain::{ConnectionConfig, DriverError, EngineKind, ServerMessage, TlsMode};
use crate::drivers::messages::MessageBuffer;
use crate::drivers::{Connector, KEEPALIVE_IDLE, Session};

use super::errors::{self, Phase};
use super::session::PostgresSession;
use super::tls::{self, Tls};

const APPLICATION_NAME: &str = "Oxbow";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// After `KEEPALIVE_IDLE` without traffic, a probe every 10 seconds; 3 unanswered probes close the socket,
/// so a dead peer is noticed about a minute after the last packet.
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(10);
const KEEPALIVE_RETRIES: u32 = 3;

/// Opens PostgreSQL sessions with tokio-postgres. TLS follows `ConnectionConfig::tls` (see `tls.rs`).
#[derive(Debug, Default, Clone, Copy)]
pub struct PostgresConnector;

impl PostgresConnector {
    /// Creates the connector; it holds no state, every `connect` builds its own TLS setup.
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl Connector for PostgresConnector {
    fn engine(&self) -> EngineKind {
        EngineKind::Postgres
    }

    async fn connect_via(
        &self,
        config: &ConnectionConfig,
        password: Option<&str>,
        via: Option<SocketAddr>,
    ) -> Result<Box<dyn Session>, DriverError> {
        let redact = |error| errors::redact(error, password.unwrap_or_default());
        let mut native = native_config(config, password, via);
        let tls = Tls::for_config(config)?;
        match open(&native, &tls).await {
            Ok((client, notices)) => {
                start_read_only(&client, config).await?;
                Ok(Box::new(PostgresSession::new(client, tls, notices).await))
            }
            // libpq's `prefer` retries without TLS when the handshake fails.
            Err(DriverError::Tls { .. }) if config.tls == TlsMode::Prefer => {
                native.ssl_mode(SslMode::Disable);
                let (client, notices) = open(&native, &Tls::Disabled).await.map_err(redact)?;
                start_read_only(&client, config).await?;
                Ok(Box::new(
                    PostgresSession::new(client, Tls::Disabled, notices).await,
                ))
            }
            Err(error) => Err(redact(error)),
        }
    }
}

/// The tokio-postgres configuration for a saved connection. Without a database, PostgreSQL uses the
/// database named like the user.
///
/// With `via` (an SSH tunnel's local end), the socket goes there through `hostaddr` while `host` stays the
/// saved one: tokio-postgres hands `host` to TLS, so the certificate is still checked against the real
/// server name.
fn native_config(
    config: &ConnectionConfig,
    password: Option<&str>,
    via: Option<SocketAddr>,
) -> Config {
    let mut native = Config::new();
    native.host(&config.host);
    match via {
        Some(via) => native.hostaddr(via.ip()).port(via.port()),
        None => native.port(config.port),
    };
    native
        .user(&config.user)
        .application_name(APPLICATION_NAME)
        .connect_timeout(CONNECT_TIMEOUT)
        // tokio-postgres enables keepalive by default, but only probes after two hours.
        .keepalives(true)
        .keepalives_idle(KEEPALIVE_IDLE)
        .keepalives_interval(KEEPALIVE_INTERVAL)
        .keepalives_retries(KEEPALIVE_RETRIES)
        .ssl_mode(tls::ssl_mode(config.tls));
    if let Some(database) = config.database.as_deref() {
        native.dbname(database);
    }
    if let Some(password) = password {
        native.password(password);
    }
    native
}

/// For a read-only connection, makes every transaction of the session read only, the ones `BEGIN` opens and
/// the implicit ones alike. A `SET` after connecting rather than a startup option, so it also works through
/// poolers that refuse startup options. A session that cannot be made read only is not handed out.
async fn start_read_only(client: &Client, config: &ConnectionConfig) -> Result<(), DriverError> {
    if !config.read_only {
        return Ok(());
    }
    client
        .batch_execute("SET default_transaction_read_only = on")
        .await
        .map_err(|error| errors::map_error(&error, Phase::Connect))
}

async fn open(native: &Config, tls: &Tls) -> Result<(Client, Arc<MessageBuffer>), DriverError> {
    let to_driver_error = |error: tokio_postgres::Error| errors::map_error(&error, Phase::Connect);
    let notices = Arc::new(MessageBuffer::default());
    let client = match tls {
        Tls::Disabled => {
            let (client, connection) = native.connect(NoTls).await.map_err(to_driver_error)?;
            spawn_connection(connection, Arc::clone(&notices));
            client
        }
        Tls::Rustls(connector) => {
            let (client, connection) = native
                .connect(connector.clone())
                .await
                .map_err(to_driver_error)?;
            spawn_connection(connection, Arc::clone(&notices));
            client
        }
    };
    Ok((client, notices))
}

/// tokio-postgres splits a connection into a `Client` and the object that does the socket I/O; it runs on
/// its own task until the client is dropped or the connection breaks. Driving it with `poll_message` (not
/// awaiting it) is what surfaces server notices: they go to `notices` for the statement that is running.
/// A notice that arrives with no statement running is cleared when the next statement starts.
fn spawn_connection<S, T>(
    mut connection: tokio_postgres::Connection<S, T>,
    notices: Arc<MessageBuffer>,
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
    T: tokio_postgres::tls::TlsStream + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        while let Some(message) = poll_fn(|cx| connection.poll_message(cx)).await {
            match message {
                Ok(AsyncMessage::Notice(notice)) => notices.push(notice_message(&notice)),
                Ok(_) => {}
                Err(error) => {
                    log::warn!("PostgreSQL connection ended with an error: {error}");
                    return;
                }
            }
        }
    });
}

fn notice_message(notice: &DbError) -> ServerMessage {
    ServerMessage {
        severity: notice.severity().to_owned(),
        message: notice.message().to_owned(),
        detail: notice.detail().map(ToOwned::to_owned),
        hint: notice.hint().map(ToOwned::to_owned),
        code: Some(notice.code().code().to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use tokio_postgres::config::{Host, SslMode};

    use super::{APPLICATION_NAME, PostgresConnector, native_config};
    use crate::domain::{ConnectionConfig, DriverError, EngineKind, TlsMode, UnreachableReason};
    use crate::drivers::Connector;

    fn saved(database: Option<&str>, tls: TlsMode) -> ConnectionConfig {
        ConnectionConfig {
            id: "pg-1".into(),
            name: "Local".into(),
            engine: EngineKind::Postgres,
            host: "db.example.com".into(),
            port: 5433,
            user: "oxbow".into(),
            database: database.map(ToOwned::to_owned),
            tls,
            ca_file: None,
            client_certificate: None,
            secret_ref: Some("keychain:pg-1".into()),
            ssh: None,
            query_timeout_seconds: None,
            read_only: false,
        }
    }

    #[test]
    fn reports_the_postgres_engine() {
        assert_eq!(PostgresConnector::new().engine(), EngineKind::Postgres);
    }

    #[test]
    fn builds_the_native_config_from_the_saved_connection() {
        let native = native_config(&saved(Some("app"), TlsMode::Require), Some("secret"), None);

        assert_eq!(native.get_hosts(), [Host::Tcp("db.example.com".into())]);
        assert_eq!(native.get_ports(), [5433]);
        assert_eq!(native.get_user(), Some("oxbow"));
        assert_eq!(native.get_dbname(), Some("app"));
        assert_eq!(native.get_password(), Some(b"secret".as_slice()));
        assert_eq!(native.get_ssl_mode(), SslMode::Require);
        assert_eq!(native.get_application_name(), Some(APPLICATION_NAME));
    }

    #[test]
    fn through_a_tunnel_dials_the_local_end_but_keeps_the_host_for_tls() {
        let via: std::net::SocketAddr = "127.0.0.1:40123".parse().unwrap();

        let native = native_config(&saved(None, TlsMode::VerifyFull), None, Some(via));

        assert_eq!(native.get_hosts(), [Host::Tcp("db.example.com".into())]);
        assert_eq!(native.get_hostaddrs(), [via.ip()]);
        assert_eq!(native.get_ports(), [40123]);
    }

    #[test]
    fn probes_an_idle_connection_with_tcp_keepalive() {
        let native = native_config(&saved(None, TlsMode::Disable), None, None);

        assert!(native.get_keepalives());
        assert_eq!(native.get_keepalives_idle(), crate::drivers::KEEPALIVE_IDLE);
        assert_eq!(native.get_keepalives_retries(), Some(3));
    }

    #[test]
    fn leaves_database_and_password_unset_when_absent() {
        let native = native_config(&saved(None, TlsMode::Disable), None, None);

        assert_eq!(native.get_dbname(), None);
        assert_eq!(native.get_password(), None);
        assert_eq!(native.get_ssl_mode(), SslMode::Disable);
    }

    #[tokio::test]
    async fn connecting_to_a_closed_port_is_unreachable() {
        let mut config = saved(None, TlsMode::Disable);
        config.host = "127.0.0.1".into();
        config.port = 1;

        let error = PostgresConnector::new()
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
        let mut config = saved(None, TlsMode::Disable);
        config.host = "no-such-host.invalid".into();

        let error = PostgresConnector::new().connect(&config, None).await.err();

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

    #[test]
    fn keeps_the_password_out_of_the_debug_output() {
        let native = native_config(&saved(None, TlsMode::Prefer), Some("hunter2"), None);

        assert!(!format!("{native:?}").contains("hunter2"));
    }
}
