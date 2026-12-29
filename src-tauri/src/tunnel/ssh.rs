//! One SSH session with a local port forward, like `ssh -N -L 127.0.0.1:<port>:<db host>:<db port>`.

use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use russh::client::{self, Handle, Msg};
use russh::keys::agent::client::{AgentClient, AgentStream};
use russh::keys::{
    Error as KeyError, PrivateKey, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate,
};
use russh::{Channel, ChannelOpenFailure, Disconnect, Error as SshError};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{JoinHandle, JoinSet};

use crate::domain::{SshAuth, SshTunnelConfig};

use super::TunnelError;
use super::known_hosts::{HostKeyStatus, KnownHosts, fingerprint};

/// How long each step of opening the tunnel may take: reaching the server with the key exchange, the
/// authentication, and the first forwarded connection to the database.
const STEP_TIMEOUT: Duration = Duration::from_secs(10);
/// An SSH keepalive after this long without traffic from the server; after `KEEPALIVE_MAX` unanswered ones
/// the session closes, so a dead server or network is noticed about two minutes after the last packet, and
/// the database session over it is reconnected (see `sessions/live_session.rs`).
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(30);
const KEEPALIVE_MAX: usize = 3;

/// An open SSH session forwarding a local port to the database. The driver connects to
/// [`SshTunnel::local_addr`]; every connection made there (the session's, a cancel request's) becomes a
/// `direct-tcpip` channel to the database through the SSH server.
///
/// Dropping it closes the listener, every forwarded connection and the SSH session.
pub struct SshTunnel {
    local_addr: SocketAddr,
    session: Arc<Handle<HostKeyCheck>>,
    forwarder: JoinHandle<()>,
}

impl std::fmt::Debug for SshTunnel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshTunnel")
            .field("local_addr", &self.local_addr)
            .finish_non_exhaustive()
    }
}

/// Where the tunnel leads, as the SSH server resolves it.
#[derive(Debug, Clone)]
struct Target {
    host: String,
    port: u16,
}

impl SshTunnel {
    /// Connects to the SSH server of `ssh`, checks its host key against `known_hosts`, authenticates with
    /// `secret` (the password or the key passphrase), and forwards a local port on 127.0.0.1 to
    /// `target_host:target_port` as the SSH server sees them. The first forwarded connection is opened
    /// here, so a server that refuses to forward fails now with a clear error instead of as a reset socket
    /// in the driver.
    pub async fn open(
        ssh: &SshTunnelConfig,
        secret: Option<&str>,
        target_host: &str,
        target_port: u16,
        known_hosts: &KnownHosts,
    ) -> Result<Self, TunnelError> {
        let mut session = connect(ssh, known_hosts).await?;
        let authenticated =
            with_timeout("authentication", authenticate(&mut session, ssh, secret)).await?;
        authenticated?;

        let local_port_error = |error: std::io::Error| TunnelError::SshUnreachable {
            message: format!("could not open a local port for the tunnel: {error}"),
        };
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(local_port_error)?;
        let local_addr = listener.local_addr().map_err(local_port_error)?;
        let target = Target {
            host: target_host.to_owned(),
            port: target_port,
        };
        let first = open_channel(&session, &target, local_addr).await?;
        let session = Arc::new(session);
        let forwarder = tokio::spawn(forward(listener, Arc::clone(&session), target, first));
        Ok(Self {
            local_addr,
            session,
            forwarder,
        })
    }

    /// The local address the driver connects to.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Whether the SSH session ended (the server went away, keepalives went unanswered): nothing goes
    /// through the tunnel any more.
    pub fn is_closed(&self) -> bool {
        self.session.is_closed() || self.forwarder.is_finished()
    }
}

impl Drop for SshTunnel {
    fn drop(&mut self) {
        // Aborting the forwarder drops its listener and the `JoinSet` of forwarded connections, which
        // aborts them too. The SSH session ends once its last handle is gone; the disconnect message just
        // tells the server why.
        self.forwarder.abort();
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let session = Arc::clone(&self.session);
        runtime.spawn(async move {
            if let Err(error) = session
                .disconnect(Disconnect::ByApplication, "", "en")
                .await
            {
                log::debug!("SSH disconnect after closing the tunnel failed: {error}");
            }
        });
    }
}

/// Runs one step of opening the tunnel, giving up after `STEP_TIMEOUT`.
async fn with_timeout<T>(step: &str, future: impl Future<Output = T>) -> Result<T, TunnelError> {
    tokio::time::timeout(STEP_TIMEOUT, future)
        .await
        .map_err(|_elapsed| TunnelError::SshUnreachable {
            message: format!(
                "the SSH server did not finish the {step} within {} seconds",
                STEP_TIMEOUT.as_secs()
            ),
        })
}

/// Reaches the server and runs the key exchange, which checks the host key.
async fn connect(
    ssh: &SshTunnelConfig,
    known_hosts: &KnownHosts,
) -> Result<Handle<HostKeyCheck>, TunnelError> {
    let config = Arc::new(client::Config {
        keepalive_interval: Some(KEEPALIVE_INTERVAL),
        keepalive_max: KEEPALIVE_MAX,
        nodelay: true,
        ..client::Config::default()
    });
    let check = HostKeyCheck {
        host: ssh.host.clone(),
        port: ssh.port,
        known_hosts: known_hosts.clone(),
        rejected: Arc::default(),
    };
    let rejected = Arc::clone(&check.rejected);
    let connecting = client::connect(config, (ssh.host.as_str(), ssh.port), check);
    match with_timeout("connection", connecting).await? {
        Ok(session) => Ok(session),
        Err(error) => {
            let rejected = rejected
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            Err(rejected.unwrap_or_else(|| unreachable(&error)))
        }
    }
}

fn unreachable(error: &SshError) -> TunnelError {
    let message = match error {
        SshError::IO(error) => error.to_string(),
        SshError::Disconnect | SshError::HUP => {
            "the server closed the connection during the handshake".into()
        }
        SshError::Version => "the server does not speak SSH".into(),
        other => format!("the SSH handshake failed: {other}"),
    };
    TunnelError::SshUnreachable { message }
}

/// The russh handler: checks the server's host key during the key exchange. A refusal surfaces from
/// `connect` as a bare "unknown key" error, so the reason is left in `rejected` for `connect` to report.
struct HostKeyCheck {
    host: String,
    port: u16,
    known_hosts: KnownHosts,
    rejected: Arc<Mutex<Option<TunnelError>>>,
}

impl client::Handler for HostKeyCheck {
    type Error = SshError;

    async fn check_server_key(
        &mut self,
        server_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        // A certificate is checked as the plain key it certifies; host certificate authorities
        // (`@cert-authority` lines) are not supported.
        let key = match server_key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.clone(),
            PublicKeyOrCertificate::Certificate(certificate) => {
                PublicKey::new(certificate.public_key().clone(), "")
            }
        };
        let problem = match self.known_hosts.check(&self.host, self.port, &key) {
            HostKeyStatus::Known => return Ok(true),
            HostKeyStatus::Unknown => TunnelError::SshUnknownHostKey {
                host: self.host.clone(),
                port: self.port,
                algorithm: key.algorithm().to_string(),
                fingerprint: fingerprint(&key),
                public_key: key.to_openssh().map_err(KeyError::from)?,
            },
            HostKeyStatus::Changed => TunnelError::SshHostKeyMismatch {
                host: self.host.clone(),
                port: self.port,
                algorithm: key.algorithm().to_string(),
                fingerprint: fingerprint(&key),
            },
        };
        *self.rejected.lock().unwrap_or_else(PoisonError::into_inner) = Some(problem);
        Ok(false)
    }
}

async fn authenticate(
    session: &mut Handle<HostKeyCheck>,
    ssh: &SshTunnelConfig,
    secret: Option<&str>,
) -> Result<(), TunnelError> {
    let user = ssh.user.as_str();
    let accepted = match &ssh.auth {
        SshAuth::Password => {
            let Some(password) = secret.filter(|secret| !secret.is_empty()) else {
                return Err(auth_failed("no SSH password is saved for this connection"));
            };
            session
                .authenticate_password(user, password)
                .await
                .map_err(|error| lost_during_auth(&error))?
                .success()
        }
        SshAuth::PrivateKey { key_file } => {
            let key = load_key(key_file.clone(), secret.map(ToOwned::to_owned)).await?;
            let hash = session
                .best_supported_rsa_hash()
                .await
                .map_err(|error| lost_during_auth(&error))?
                .flatten();
            session
                .authenticate_publickey(user, PrivateKeyWithHashAlg::new(Arc::new(key), hash))
                .await
                .map_err(|error| lost_during_auth(&error))?
                .success()
        }
        SshAuth::Agent => return authenticate_with_agent(session, user).await,
    };
    if accepted {
        return Ok(());
    }
    Err(auth_failed(match &ssh.auth {
        SshAuth::Password => format!("the password for {user} was not accepted"),
        _ => format!("the key was not accepted for {user}"),
    }))
}

/// Offers each key of the running ssh-agent in turn, like `ssh` does.
async fn authenticate_with_agent(
    session: &mut Handle<HostKeyCheck>,
    user: &str,
) -> Result<(), TunnelError> {
    let agent_error = |message: String| TunnelError::SshAgent { message };
    let mut agent = connect_agent().await?;
    let identities = agent
        .request_identities()
        .await
        .map_err(|error| agent_error(error.to_string()))?;
    if identities.is_empty() {
        return Err(agent_error(
            "ssh-agent holds no keys (add one with ssh-add)".into(),
        ));
    }
    let hash = session
        .best_supported_rsa_hash()
        .await
        .map_err(|error| lost_during_auth(&error))?
        .flatten();
    for identity in &identities {
        let key = identity.public_key().into_owned();
        let hash = key.algorithm().is_rsa().then_some(hash).flatten();
        let result = session
            .authenticate_publickey_with(user, key, hash, &mut agent)
            .await
            .map_err(|error| agent_error(error.to_string()))?;
        if result.success() {
            return Ok(());
        }
    }
    Err(auth_failed(format!(
        "none of the {} keys in ssh-agent was accepted for {user}",
        identities.len()
    )))
}

/// The agent's stream, whichever kind the platform uses.
type AgentConnection = AgentClient<Box<dyn AgentStream + Send + Unpin>>;

/// The agent behind `SSH_AUTH_SOCK`, like `ssh` uses.
#[cfg(unix)]
async fn connect_agent() -> Result<AgentConnection, TunnelError> {
    let agent = AgentClient::connect_env()
        .await
        .map_err(|error| TunnelError::SshAgent {
            message: match error {
                KeyError::EnvVar(_) => "no ssh-agent is running (SSH_AUTH_SOCK is not set)".into(),
                other => other.to_string(),
            },
        })?;
    Ok(AgentClient::connect(agent.into_inner()))
}

/// Windows' OpenSSH agent (or the pipe `SSH_AUTH_SOCK` names), and Pageant when that pipe is not
/// there: PuTTY users keep their keys in Pageant instead.
#[cfg(windows)]
async fn connect_agent() -> Result<AgentConnection, TunnelError> {
    const OPENSSH_AGENT_PIPE: &str = r"\\.\pipe\openssh-ssh-agent";
    let pipe = std::env::var("SSH_AUTH_SOCK").unwrap_or_else(|_| OPENSSH_AGENT_PIPE.into());
    if let Ok(agent) = AgentClient::connect_named_pipe(&pipe).await {
        return Ok(AgentClient::connect(agent.into_inner()));
    }
    let agent = AgentClient::connect_pageant()
        .await
        .map_err(|_| TunnelError::SshAgent {
            message: "no ssh-agent is running (start the OpenSSH Authentication Agent service \
                      or Pageant)"
                .into(),
        })?;
    Ok(AgentClient::connect(agent.into_inner()))
}

/// Reads and, with a passphrase, decrypts the key off the async runtime: the OpenSSH format's key
/// derivation (bcrypt) takes a noticeable fraction of a second on purpose.
async fn load_key(path: PathBuf, passphrase: Option<String>) -> Result<PrivateKey, TunnelError> {
    let display = path.display().to_string();
    let path = expand_home(path);
    let loaded = tokio::task::spawn_blocking(move || {
        let passphrase = passphrase.filter(|passphrase| !passphrase.is_empty());
        let has_passphrase = passphrase.is_some();
        russh::keys::load_secret_key(&path, passphrase.as_deref())
            .map_err(|error| key_error(&error, has_passphrase))
    })
    .await
    .map_err(|error| TunnelError::SshKey {
        message: format!("reading the key failed: {error}"),
    })?;
    loaded.map_err(|message| TunnelError::SshKey {
        message: format!("{display}: {message}"),
    })
}

/// `~/…` as people type it (and as `ssh` reads it), resolved against the home directory.
fn expand_home(path: PathBuf) -> PathBuf {
    let Ok(rest) = path.strip_prefix("~") else {
        return path;
    };
    match std::env::home_dir() {
        Some(home) => home.join(rest),
        None => path,
    }
}

fn key_error(error: &KeyError, has_passphrase: bool) -> String {
    match error {
        KeyError::IO(error) => format!("could not read the file ({error})"),
        KeyError::KeyIsEncrypted => "the key is protected by a passphrase; enter it".into(),
        _ if has_passphrase => format!("could not decrypt the key; check the passphrase ({error})"),
        other => format!("not a private key Oxbow can read ({other})"),
    }
}

fn auth_failed(message: impl Into<String>) -> TunnelError {
    TunnelError::SshAuthFailed {
        message: message.into(),
    }
}

fn lost_during_auth(error: &SshError) -> TunnelError {
    TunnelError::SshUnreachable {
        message: format!("the connection failed during authentication: {error}"),
    }
}

/// Opens a `direct-tcpip` channel to the target: the SSH server connects to the database for us.
async fn open_channel(
    session: &Handle<HostKeyCheck>,
    target: &Target,
    originator: SocketAddr,
) -> Result<Channel<Msg>, TunnelError> {
    let opening = session.channel_open_direct_tcpip(
        target.host.as_str(),
        u32::from(target.port),
        originator.ip().to_string(),
        u32::from(originator.port()),
    );
    let refused = |message: String| TunnelError::SshForwardRefused {
        host: target.host.clone(),
        port: target.port,
        message,
    };
    match tokio::time::timeout(STEP_TIMEOUT, opening).await {
        Ok(Ok(channel)) => Ok(channel),
        Ok(Err(SshError::ChannelOpenFailure(reason))) => Err(refused(open_failure(&reason))),
        Ok(Err(error)) => Err(refused(error.to_string())),
        Err(_elapsed) => Err(refused(format!(
            "no answer within {} seconds",
            STEP_TIMEOUT.as_secs()
        ))),
    }
}

fn open_failure(reason: &ChannelOpenFailure) -> String {
    match reason {
        ChannelOpenFailure::AdministrativelyProhibited => {
            "port forwarding is disabled on the SSH server (AllowTcpForwarding)".into()
        }
        ChannelOpenFailure::ConnectFailed => {
            "the database host or port is unreachable from the SSH server".into()
        }
        ChannelOpenFailure::ResourceShortage => "the SSH server is out of resources".into(),
        ChannelOpenFailure::UnknownChannelType => {
            "the SSH server does not support port forwarding".into()
        }
        ChannelOpenFailure::Other { reason, .. } => reason.clone(),
    }
}

/// Accepts local connections and pipes each through its own channel, until the tunnel is dropped (which
/// aborts this task and, with the `JoinSet`, every connection) or the SSH session ends.
async fn forward(
    listener: TcpListener,
    session: Arc<Handle<HostKeyCheck>>,
    target: Target,
    first: Channel<Msg>,
) {
    let mut connections = JoinSet::new();
    let mut first = Some(first);
    while !session.is_closed() {
        let (socket, peer) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(error) => {
                // Out of file descriptors and the like: wait a little instead of spinning.
                log::warn!("the SSH tunnel could not accept a connection: {error}");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        while connections.try_join_next().is_some() {}
        let session = Arc::clone(&session);
        let target = target.clone();
        let channel = first.take();
        connections.spawn(async move {
            let channel = match channel {
                Some(channel) => channel,
                None => match open_channel(&session, &target, peer).await {
                    Ok(channel) => channel,
                    Err(error) => {
                        log::warn!("the SSH tunnel could not forward a connection: {error}");
                        return;
                    }
                },
            };
            pipe(socket, channel).await;
        });
    }
}

async fn pipe(mut socket: TcpStream, channel: Channel<Msg>) {
    let mut stream = channel.into_stream();
    if let Err(error) = tokio::io::copy_bidirectional(&mut socket, &mut stream).await {
        log::debug!("a forwarded connection of the SSH tunnel ended: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_key_file_says_it_could_not_be_read() {
        let error = KeyError::IO(std::io::Error::from(std::io::ErrorKind::NotFound));

        assert!(key_error(&error, false).starts_with("could not read the file"));
    }

    #[test]
    fn a_key_path_under_the_home_directory_may_start_with_a_tilde() {
        let home = std::env::home_dir().unwrap();

        assert_eq!(
            expand_home("~/.ssh/id_ed25519".into()),
            home.join(".ssh/id_ed25519")
        );
        assert_eq!(expand_home("/keys/id".into()), PathBuf::from("/keys/id"));
        assert_eq!(expand_home("~other/id".into()), PathBuf::from("~other/id"));
    }

    #[test]
    fn an_encrypted_key_without_passphrase_asks_for_it() {
        assert!(key_error(&KeyError::KeyIsEncrypted, false).contains("passphrase"));
    }

    #[test]
    fn a_refused_forward_names_the_sshd_setting() {
        let message = open_failure(&ChannelOpenFailure::AdministrativelyProhibited);

        assert!(message.contains("AllowTcpForwarding"));
    }

    #[tokio::test]
    async fn an_ssh_server_that_is_not_listening_is_unreachable() {
        let ssh = SshTunnelConfig {
            host: "127.0.0.1".into(),
            port: 1,
            user: "nobody".into(),
            auth: SshAuth::Agent,
            secret_ref: None,
        };

        let error = SshTunnel::open(&ssh, None, "db", 5432, &KnownHosts::default())
            .await
            .err();

        assert!(
            matches!(error, Some(TunnelError::SshUnreachable { .. })),
            "{error:?}"
        );
    }

    #[test]
    fn errors_serialize_with_an_ssh_kind_and_camel_case_fields() {
        let error = TunnelError::SshUnknownHostKey {
            host: "bastion".into(),
            port: 22,
            algorithm: "ssh-ed25519".into(),
            fingerprint: "SHA256:abc".into(),
            public_key: "ssh-ed25519 AAAA".into(),
        };

        let json = serde_json::to_value(&error).unwrap();

        assert_eq!(json["kind"], "sshUnknownHostKey");
        assert_eq!(json["publicKey"], "ssh-ed25519 AAAA");
    }
}
