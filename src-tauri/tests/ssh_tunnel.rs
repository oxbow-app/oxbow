//! Connections through an SSH tunnel, against the compose `sshd` on `localhost:22229`, which reaches the
//! compose databases by their service names (`postgres:5432`, `mysql:3306`). Its host key is generated when
//! the container is created, so every test starts from empty known hosts files and learns the key through
//! the "unknown host" error, as a user would. Run with the compose services up:
//!
//! `cargo test --all-features --test ssh_tunnel -- --ignored`
//!
//! The reconnect test kills the container's SSH sessions with `docker exec` on `oxbow-sshd-1` (the
//! container name when compose runs from a checkout named `oxbow`); set `OXBOW_SSHD_CONTAINER` otherwise.

#![cfg(feature = "contract-tests")]

mod client_cert_support;

use oxbow_lib::drivers::BatchSink;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use oxbow_lib::connections::ConnectionService;
use oxbow_lib::connections::ConnectionStore;
use oxbow_lib::domain::{
    Cell, ConnectionConfig, DriverError, EngineKind, SshAuth, SshTunnelConfig, TlsMode,
};
use oxbow_lib::drivers::DriverRegistry;
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::mysql::MySqlConnector;
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::secrets::{InMemorySecretStore, SecretStore};
use oxbow_lib::sessions::{ConnectionEvent, SessionError, SessionServices};
use oxbow_lib::tunnel::{KnownHosts, SshTunnel, TunnelError};
use tokio::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

const SSH_PORT: u16 = 22229;
const SSH_PASSWORD: &str = "oxbow";
const DB_PASSWORD: &str = "oxbow";
const KEY_PASSPHRASE: &str = "oxbow-test";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn ssh(auth: SshAuth) -> SshTunnelConfig {
    SshTunnelConfig {
        host: "127.0.0.1".into(),
        port: SSH_PORT,
        user: "oxbow".into(),
        auth,
        secret_ref: None,
    }
}

fn key(name: &str) -> SshAuth {
    SshAuth::PrivateKey {
        key_file: fixture("ssh").join(name),
    }
}

fn postgres(id: &str, auth: SshAuth) -> ConnectionConfig {
    ConnectionConfig {
        id: id.into(),
        name: "PostgreSQL through SSH".into(),
        engine: EngineKind::Postgres,
        host: "postgres".into(),
        port: 5432,
        user: "oxbow".into(),
        database: Some("oxbow".into()),
        tls: TlsMode::Disable,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: Some(ssh(auth)),
        query_timeout_seconds: None,
        read_only: false,
    }
}

fn mysql(id: &str, auth: SshAuth) -> ConnectionConfig {
    ConnectionConfig {
        id: id.into(),
        name: "MySQL through SSH".into(),
        engine: EngineKind::MySql,
        host: "mysql".into(),
        port: 3306,
        user: "oxbow".into(),
        database: Some("oxbow".into()),
        tls: TlsMode::Disable,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: Some(ssh(auth)),
        query_timeout_seconds: None,
        read_only: false,
    }
}

/// The reconnect test kills every SSH session on the server, so it runs alone: it holds this lock for
/// writing, every other test for reading.
static SSH_SERVER: RwLock<()> = RwLock::const_new(());

enum ServerUse {
    Shared(#[expect(dead_code, reason = "held for its drop")] RwLockReadGuard<'static, ()>),
    Exclusive(#[expect(dead_code, reason = "held for its drop")] RwLockWriteGuard<'static, ()>),
}

struct Fixture {
    _server: ServerUse,
    dir: tempfile::TempDir,
    connections: Arc<ConnectionStore>,
    secrets: Arc<InMemorySecretStore>,
    known_hosts: Arc<KnownHosts>,
    events: Arc<Mutex<Vec<ConnectionEvent>>>,
    service: SessionServices,
}

impl Fixture {
    async fn new() -> Self {
        Self::build(ServerUse::Shared(SSH_SERVER.read().await))
    }

    /// A fixture for a test that disturbs the SSH server: no other test runs meanwhile.
    async fn exclusive() -> Self {
        Self::build(ServerUse::Exclusive(SSH_SERVER.write().await))
    }

    fn build(server: ServerUse) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let connections = Arc::new(ConnectionStore::new(dir.path().join("connections.json")));
        let secrets = Arc::new(InMemorySecretStore::new());
        let known_hosts = Arc::new(KnownHosts::new(
            Some(dir.path().join("user_known_hosts")),
            Some(dir.path().join("oxbow_known_hosts")),
        ));
        let mut registry = DriverRegistry::default();
        registry.register(Arc::new(PostgresConnector::new()));
        registry.register(Arc::new(MySqlConnector::new()));
        let events = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&events);
        let service = SessionServices::builder(
            Arc::new(registry),
            Arc::clone(&connections),
            Arc::clone(&secrets) as Arc<dyn SecretStore>,
        )
        .with_known_hosts(Arc::clone(&known_hosts))
        .with_connection_listener(Arc::new(move |event| recorded.lock().unwrap().push(event)))
        .build();
        Self {
            _server: server,
            dir,
            connections,
            secrets,
            known_hosts,
            events,
            service,
        }
    }

    fn save(&self, config: &ConnectionConfig, ssh_secret: Option<&str>) {
        ConnectionService::new(&self.connections, &*self.secrets)
            .save_connection(config.clone(), Some(DB_PASSWORD), ssh_secret)
            .unwrap();
    }

    /// Tries a connection, expects the "unknown host" error, and trusts the key it carries, as the
    /// "Trust and connect" button does. Returns the error.
    async fn trust_the_server(&self) -> TunnelError {
        let error = self
            .service
            .connector
            .test_connection(
                &postgres("probe", SshAuth::Password),
                Some(DB_PASSWORD),
                Some(SSH_PASSWORD),
            )
            .await
            .err();
        let Some(SessionError::Tunnel(error)) = error else {
            panic!("expected an unknown host key, got {error:?}");
        };
        let TunnelError::SshUnknownHostKey {
            host,
            port,
            public_key,
            ..
        } = &error
        else {
            panic!("expected an unknown host key, got {error:?}");
        };
        self.known_hosts.trust(host, *port, public_key).unwrap();
        error
    }

    async fn value(&self, session_id: &str, sql: &str) -> Result<Cell, SessionError> {
        let sink = Arc::new(RecordingSink::default());
        self.service
            .runner
            .run(
                session_id,
                sql,
                &[],
                None,
                Arc::clone(&sink) as Arc<dyn BatchSink>,
                Arc::new(|_| {}),
            )
            .await?;
        let cells: Vec<Cell> = sink
            .events()
            .into_iter()
            .flat_map(|event| match event {
                SinkEvent::Rows(rows) => rows.into_iter().flatten().collect(),
                SinkEvent::Columns(_) => Vec::new(),
            })
            .collect();
        Ok(cells.into_iter().next().expect("one value"))
    }

    async fn test(
        &self,
        config: &ConnectionConfig,
        ssh_secret: Option<&str>,
    ) -> Result<(), SessionError> {
        self.service
            .connector
            .test_connection(config, Some(DB_PASSWORD), ssh_secret)
            .await
    }
}

fn tunnel_error(result: Result<(), SessionError>) -> TunnelError {
    match result {
        Err(SessionError::Tunnel(error)) => error,
        other => panic!("expected a tunnel error, got {other:?}"),
    }
}

#[tokio::test]
#[ignore = "needs the compose sshd, PostgreSQL and MySQL (docker compose)"]
async fn an_unknown_server_is_reported_with_its_fingerprint_until_trusted() {
    let fx = Fixture::new().await;

    let error = fx.trust_the_server().await;

    let TunnelError::SshUnknownHostKey {
        host,
        port,
        fingerprint,
        ..
    } = error
    else {
        unreachable!()
    };
    assert_eq!((host.as_str(), port), ("127.0.0.1", SSH_PORT));
    assert!(fingerprint.starts_with("SHA256:"), "{fingerprint}");
    let trusted = std::fs::read_to_string(fx.dir.path().join("oxbow_known_hosts")).unwrap();
    assert!(trusted.contains(&format!("[127.0.0.1]:{SSH_PORT}")));
    assert!(!fx.dir.path().join("user_known_hosts").exists());
    fx.test(&postgres("c1", SshAuth::Password), Some(SSH_PASSWORD))
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "needs the compose sshd, PostgreSQL and MySQL (docker compose)"]
async fn a_host_key_that_differs_from_the_recorded_one_is_refused() {
    let fx = Fixture::new().await;
    let TunnelError::SshUnknownHostKey { algorithm, .. } = fx.trust_the_server().await else {
        unreachable!()
    };
    assert_eq!(
        algorithm, "ssh-ed25519",
        "the test below needs an ed25519 host key"
    );
    // Another ed25519 key (a public test key from russh) recorded for the same server in the user's file.
    std::fs::write(
        fx.dir.path().join("user_known_hosts"),
        format!(
            "[127.0.0.1]:{SSH_PORT} ssh-ed25519 \
             AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ\n"
        ),
    )
    .unwrap();

    let error = tunnel_error(
        fx.test(&postgres("c1", SshAuth::Password), Some(SSH_PASSWORD))
            .await,
    );

    assert!(
        matches!(error, TunnelError::SshHostKeyMismatch { .. }),
        "{error:?}"
    );
}

#[tokio::test]
#[ignore = "needs the compose sshd, PostgreSQL and MySQL (docker compose)"]
async fn postgres_runs_queries_through_a_password_tunnel() {
    let fx = Fixture::new().await;
    fx.trust_the_server().await;
    let config = postgres("c1", SshAuth::Password);
    fx.save(&config, Some(SSH_PASSWORD));

    let session = fx.service.pool.open("c1").await.unwrap();

    // The server sees the connection coming from the SSH container, not from this machine.
    let client = fx
        .value(&session, "SELECT host(inet_client_addr())")
        .await
        .unwrap();
    assert!(matches!(client, Cell::Text(_)), "{client:?}");
    assert_eq!(
        fx.value(&session, "SELECT 40 + 2").await.unwrap(),
        Cell::Int(42)
    );
}

#[tokio::test]
#[ignore = "needs the compose sshd, PostgreSQL and MySQL (docker compose)"]
async fn mysql_runs_queries_through_a_key_tunnel() {
    let fx = Fixture::new().await;
    fx.trust_the_server().await;
    fx.save(&mysql("c1", key("test_only_id_ed25519")), None);

    let session = fx.service.pool.open("c1").await.unwrap();

    assert_eq!(
        fx.value(&session, "SELECT 40 + 2").await.unwrap(),
        Cell::Int(42)
    );
}

#[tokio::test]
#[ignore = "needs the compose sshd, PostgreSQL and MySQL (docker compose)"]
async fn an_encrypted_key_needs_its_passphrase() {
    let fx = Fixture::new().await;
    fx.trust_the_server().await;
    let config = mysql("c1", key("test_only_id_ed25519_encrypted"));

    let without = tunnel_error(fx.test(&config, None).await);
    let with = fx.test(&config, Some(KEY_PASSPHRASE)).await;

    assert!(matches!(without, TunnelError::SshKey { .. }), "{without:?}");
    assert!(with.is_ok(), "{with:?}");
}

#[tokio::test]
#[ignore = "needs the compose sshd, PostgreSQL and MySQL (docker compose)"]
async fn a_wrong_ssh_password_is_an_authentication_error() {
    let fx = Fixture::new().await;
    fx.trust_the_server().await;

    let error = tunnel_error(
        fx.test(&postgres("c1", SshAuth::Password), Some("not-the-password"))
            .await,
    );

    assert!(
        matches!(error, TunnelError::SshAuthFailed { .. }),
        "{error:?}"
    );
    assert!(!error.to_string().contains("not-the-password"));
}

#[tokio::test]
#[ignore = "needs the compose sshd, PostgreSQL and MySQL (docker compose)"]
async fn a_database_the_ssh_server_cannot_reach_is_a_refused_forward() {
    let fx = Fixture::new().await;
    fx.trust_the_server().await;
    let mut config = postgres("c1", SshAuth::Password);
    config.port = 1;

    let error = tunnel_error(fx.test(&config, Some(SSH_PASSWORD)).await);

    assert!(
        matches!(&error, TunnelError::SshForwardRefused { host, port: 1, .. } if host == "postgres"),
        "{error:?}"
    );
}

#[tokio::test]
#[ignore = "needs the compose sshd, PostgreSQL and MySQL (docker compose)"]
async fn tls_through_the_tunnel_checks_the_certificate_against_the_database_host() {
    let fx = Fixture::new().await;
    fx.trust_the_server().await;
    let mut config = postgres("c1", SshAuth::Password);
    config.ca_file = Some(fixture("tls/ca.crt"));

    // verify-ca checks the chain only: it works through the tunnel.
    config.tls = TlsMode::VerifyCa;
    let verify_ca = fx.test(&config, Some(SSH_PASSWORD)).await;
    // verify-full checks the name too. The test certificate names `localhost`; the database host is
    // `postgres`, and the error must name it (not 127.0.0.1, the tunnel's local end).
    config.tls = TlsMode::VerifyFull;
    let verify_full = fx.test(&config, Some(SSH_PASSWORD)).await;

    assert!(verify_ca.is_ok(), "{verify_ca:?}");
    assert!(
        matches!(&verify_full, Err(SessionError::Driver(DriverError::Tls { message })) if message.contains("postgres") && !message.contains("127.0.0.1")),
        "{verify_full:?}"
    );
}

#[tokio::test]
#[ignore = "needs the compose sshd, PostgreSQL and MySQL (docker compose)"]
async fn a_client_certificate_logs_in_through_the_tunnel() {
    client_cert_support::ensure_postgres_cert_user().await;
    client_cert_support::ensure_mysql_cert_user().await;
    let fx = Fixture::new().await;
    fx.trust_the_server().await;
    let with_certificate = |mut config: ConnectionConfig| {
        config.user = client_cert_support::CERT_USER.into();
        config.tls = TlsMode::VerifyCa;
        config.ca_file = Some(fixture("tls/ca.crt"));
        config.client_certificate =
            Some(client_cert_support::certificate("client.crt", "client.key"));
        config
    };
    let postgres = with_certificate(postgres("c1", SshAuth::Password));
    let mut mysql = with_certificate(mysql("c2", SshAuth::Password));
    // MySQL's verify-ca checks the host name too (see `drivers/mysql/tls.rs`), and the test certificate
    // names `localhost`, not `mysql`.
    mysql.tls = TlsMode::Require;
    // The certificate user has no grants, not even on the `oxbow` database.
    mysql.database = None;

    let postgres_result = fx.test(&postgres, Some(SSH_PASSWORD)).await;
    let mysql_result = fx.test(&mysql, Some(SSH_PASSWORD)).await;
    let postgres_without = fx
        .test(
            &ConnectionConfig {
                client_certificate: None,
                ..postgres.clone()
            },
            Some(SSH_PASSWORD),
        )
        .await;

    assert!(postgres_result.is_ok(), "{postgres_result:?}");
    assert!(mysql_result.is_ok(), "{mysql_result:?}");
    assert!(
        matches!(
            &postgres_without,
            Err(SessionError::Driver(DriverError::ClientCertificate { .. }))
        ),
        "{postgres_without:?}"
    );
}

#[tokio::test]
#[ignore = "needs the compose sshd, PostgreSQL and MySQL (docker compose)"]
async fn mysql_tls_through_the_tunnel_names_the_database_host() {
    let fx = Fixture::new().await;
    fx.trust_the_server().await;
    let mut config = mysql("c1", SshAuth::Password);
    config.tls = TlsMode::Require;
    let require = fx.test(&config, Some(SSH_PASSWORD)).await;
    config.tls = TlsMode::VerifyFull;
    config.ca_file = Some(fixture("tls/ca.crt"));
    let verify_full = fx.test(&config, Some(SSH_PASSWORD)).await;

    assert!(require.is_ok(), "{require:?}");
    assert!(
        matches!(&verify_full, Err(SessionError::Driver(DriverError::Tls { message })) if message.contains("mysql") && !message.contains("127.0.0.1")),
        "{verify_full:?}"
    );
}

#[tokio::test]
#[ignore = "needs the compose sshd, PostgreSQL and MySQL (docker compose)"]
async fn a_session_whose_tunnel_died_reconnects_with_a_new_tunnel() {
    let fx = Fixture::exclusive().await;
    fx.trust_the_server().await;
    fx.save(&postgres("c1", SshAuth::Password), Some(SSH_PASSWORD));
    let session = fx.service.pool.open("c1").await.unwrap();
    let old_pid = fx.value(&session, "SELECT pg_backend_pid()").await.unwrap();

    kill_ssh_sessions();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let new_pid = fx.value(&session, "SELECT pg_backend_pid()").await;

    assert!(
        matches!(&new_pid, Ok(pid) if *pid != old_pid),
        "{new_pid:?}"
    );
    assert!(
        fx.events()
            .iter()
            .any(|event| matches!(event, ConnectionEvent::Reconnected { .. })),
        "{:?}",
        fx.events()
    );
}

impl Fixture {
    fn events(&self) -> Vec<ConnectionEvent> {
        self.events.lock().unwrap().clone()
    }
}

/// Ends every SSH session on the test server, as a dropped network or a restarted bastion would.
fn kill_ssh_sessions() {
    let container = std::env::var("OXBOW_SSHD_CONTAINER").unwrap_or_else(|_| "oxbow-sshd-1".into());
    let status = std::process::Command::new("docker")
        .args([
            "exec",
            &container,
            "pkill",
            "-f",
            "sshd-session[^ ]*: oxbow",
        ])
        .status()
        .expect("docker runs");
    assert!(status.success(), "pkill in {container} failed: {status}");
}

#[tokio::test]
#[ignore = "needs the compose sshd, PostgreSQL and MySQL (docker compose)"]
async fn dropping_the_tunnel_closes_its_local_port() {
    let fx = Fixture::new().await;
    fx.trust_the_server().await;
    let tunnel = SshTunnel::open(
        &ssh(SshAuth::Password),
        Some(SSH_PASSWORD),
        "postgres",
        5432,
        &fx.known_hosts,
    )
    .await
    .unwrap();
    let local = tunnel.local_addr();
    assert!(tokio::net::TcpStream::connect(local).await.is_ok());

    drop(tunnel);
    tokio::time::sleep(Duration::from_millis(100)).await;

    assert!(tokio::net::TcpStream::connect(local).await.is_err());
}
