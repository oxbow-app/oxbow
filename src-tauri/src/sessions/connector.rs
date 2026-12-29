//! Opening database connections for saved connections: their secrets, their SSH tunnel and the engine's driver.

use std::sync::Arc;

use crate::connections::{ConnectionService, ConnectionServiceError, ConnectionStore};
use crate::domain::ConnectionConfig;
use crate::drivers::{DriverRegistry, ServerIdentity, SessionContinuity, SessionSnapshot};
use crate::secrets::SecretStore;
use crate::tunnel::{KnownHosts, SshTunnel};

use super::error::SessionError;
use super::live_session::WatchedSession;

/// A database user to log in as instead of the saved connection's own, and where its password is in the
/// secret store (`None`: no password). Holds no secret. The MCP opens its sessions with one when the user set
/// a separate user for agents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    pub user: String,
    pub secret_ref: Option<String>,
}

/// Opens connections with the saved config and secrets of a connection, through its SSH tunnel when it has
/// one. It keeps no connection: the session pool owns them.
pub struct SessionConnector {
    registry: Arc<DriverRegistry>,
    connections: Arc<ConnectionStore>,
    secrets: Arc<dyn SecretStore>,
    known_hosts: Arc<KnownHosts>,
}

impl SessionConnector {
    /// `known_hosts` are the SSH host keys to trust for tunnels: a host missing from them fails with
    /// `sshUnknownHostKey`.
    pub fn new(
        registry: Arc<DriverRegistry>,
        connections: Arc<ConnectionStore>,
        secrets: Arc<dyn SecretStore>,
        known_hosts: Arc<KnownHosts>,
    ) -> Self {
        Self {
            registry,
            connections,
            secrets,
            known_hosts,
        }
    }

    /// The saved config of `connection_id`, with `database` instead of the saved one when given, and a new
    /// connection for it as `login` when given, else as the saved user. The saved connection itself is never
    /// touched, except for the engine the server reports (see `adopt_detected_engine`).
    pub(super) async fn connect_saved(
        &self,
        connection_id: &str,
        database: Option<&str>,
        login: Option<&Login>,
    ) -> Result<(ConnectionConfig, WatchedSession), SessionError> {
        let Some(mut config) = self
            .connections
            .get(connection_id)
            .map_err(ConnectionServiceError::from)?
        else {
            return Err(SessionError::ConnectionNotFound {
                connection_id: connection_id.to_owned(),
            });
        };
        if let Some(database) = database {
            config.database = Some(database.to_owned());
        }
        let session = self.connect(&config, login).await?;
        self.adopt_detected_engine(&mut config, &session);
        Ok((config, session))
    }

    /// A connection saved as MySQL may be MariaDB (or the other way round): when the server says which it
    /// is, the saved engine follows, so the name and icon stay right next time. Only the engine changes in
    /// the saved connection; a failed save is logged and the session keeps the detected engine anyway.
    fn adopt_detected_engine(&self, config: &mut ConnectionConfig, session: &WatchedSession) {
        let Some(detected) = session.detected_engine() else {
            return;
        };
        if detected == config.engine {
            return;
        }
        config.engine = detected;
        let saved = self.connections.get(&config.id);
        let Ok(Some(mut saved)) = saved else {
            return;
        };
        saved.engine = detected;
        if let Err(error) = self.connections.save(saved) {
            log::warn!("could not save the detected engine: {error}");
        }
    }

    /// Opens a connection for `config` with the secrets from the secret store, as `login` when given.
    pub(super) async fn connect(
        &self,
        config: &ConnectionConfig,
        login: Option<&Login>,
    ) -> Result<WatchedSession, SessionError> {
        let (password, ssh_secret) = self.saved_secrets(config, login, true, true).await?;
        let Some(login) = login else {
            return self
                .connect_with(config, password.as_deref(), ssh_secret.as_deref())
                .await;
        };
        let config = ConnectionConfig {
            user: login.user.clone(),
            ..config.clone()
        };
        self.connect_with(&config, password.as_deref(), ssh_secret.as_deref())
            .await
    }

    /// The saved password (of `login` when given, else of `config`) and the SSH secret of `config`, each only
    /// when asked for. Read on a blocking thread: the Keychain may show a dialog and wait for the user, and a
    /// runtime worker stuck in it also stalls tasks queued on that worker (other tabs, the MCP server).
    async fn saved_secrets(
        &self,
        config: &ConnectionConfig,
        login: Option<&Login>,
        password: bool,
        ssh_secret: bool,
    ) -> Result<(Option<String>, Option<String>), SessionError> {
        let connections = Arc::clone(&self.connections);
        let secrets = Arc::clone(&self.secrets);
        let config = config.clone();
        let login_secret = login.map(|login| login.secret_ref.clone());
        tokio::task::spawn_blocking(move || {
            let service = ConnectionService::new(&connections, &*secrets);
            let password = match (password, login_secret) {
                (false, _) => None,
                (true, None) => service.password_for(&config.id)?,
                (true, Some(None)) => None,
                (true, Some(Some(reference))) => secrets
                    .get(&reference)
                    .map_err(ConnectionServiceError::from)?,
            };
            let ssh_secret = if ssh_secret {
                service.ssh_secret_for(&config)?
            } else {
                None
            };
            Ok((password, ssh_secret))
        })
        .await
        .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
    }

    /// Opens the SSH tunnel of `config`, if it has one, then the connection, through the tunnel's local
    /// port when there is one.
    async fn connect_with(
        &self,
        config: &ConnectionConfig,
        password: Option<&str>,
        ssh_secret: Option<&str>,
    ) -> Result<WatchedSession, SessionError> {
        let connector = self.registry.connector(config.engine)?;
        let tunnel = match &config.ssh {
            Some(ssh) => Some(
                SshTunnel::open(
                    ssh,
                    ssh_secret,
                    &config.host,
                    config.port,
                    &self.known_hosts,
                )
                .await?,
            ),
            None => None,
        };
        let via = tunnel.as_ref().map(SshTunnel::local_addr);
        let session = connector.connect_via(config, password, via).await?;
        Ok(WatchedSession::through(session, tunnel))
    }

    /// Connects with `config`, through its SSH tunnel if it has one, and drops the session (and the
    /// tunnel) right away. Without a `password` or `ssh_secret`, a saved connection with the same id uses
    /// its saved one, so editing a saved connection does not require typing them again.
    pub async fn test_connection(
        &self,
        config: &ConnectionConfig,
        password: Option<&str>,
        ssh_secret: Option<&str>,
    ) -> Result<(), SessionError> {
        let (saved_password, saved_ssh_secret) = self
            .saved_secrets(config, None, password.is_none(), ssh_secret.is_none())
            .await?;
        self.connect_with(
            config,
            password.or(saved_password.as_deref()),
            ssh_secret.or(saved_ssh_secret.as_deref()),
        )
        .await?;
        Ok(())
    }

    /// A new connection for `config`, in the database of `snapshot`, with its time zone set again.
    pub(super) async fn connect_replacement(
        &self,
        config: &ConnectionConfig,
        login: Option<&Login>,
        snapshot: &SessionSnapshot,
    ) -> Result<WatchedSession, SessionError> {
        let mut config = config.clone();
        if let Some(database) = &snapshot.database {
            config.database = Some(database.clone());
        }
        // A lost connection's tunnel may be dead too: the new connection always opens a new tunnel (the old
        // one closes when the lost session is dropped).
        let session = self.connect(&config, login).await?;
        // The session is usable without its old zone; values then show in the server's default zone,
        // under that zone's label.
        if let Err(error) = session.restore(snapshot).await {
            log::warn!("could not restore the session state after reconnecting: {error}");
        }
        Ok(session)
    }

    /// Deletes the saved connection `connection_id` and its secret.
    pub(super) async fn delete_saved(&self, connection_id: &str) -> Result<(), SessionError> {
        // Deleting the secrets goes through the Keychain; see `saved_secrets`.
        let (connections, secrets) = (Arc::clone(&self.connections), Arc::clone(&self.secrets));
        let id = connection_id.to_owned();
        tokio::task::spawn_blocking(move || {
            ConnectionService::new(&connections, &*secrets).delete_connection(&id)
        })
        .await
        .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))?;
        Ok(())
    }
}
