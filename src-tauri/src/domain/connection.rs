use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EngineKind {
    Postgres,
    MySql,
    /// Served by the MySQL driver: the wire protocol and nearly all of the SQL are the same. It is a
    /// separate kind so the app shows the right name and icon; the few differences live in the driver.
    MariaDb,
    Sqlite,
}

impl EngineKind {
    /// Whether a database of this engine is a file the connection opens, rather than one a server holds:
    /// its `database` is a path, not a name, and there is no other database to switch to.
    pub fn database_is_file(self) -> bool {
        match self {
            Self::Sqlite => true,
            Self::Postgres | Self::MySql | Self::MariaDb => false,
        }
    }
}

/// How the connection negotiates TLS. The modes and their meaning are libpq's `sslmode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TlsMode {
    Disable,
    /// Encrypt when the server offers TLS, without checking its certificate.
    #[default]
    Prefer,
    /// Always encrypt, without checking the certificate.
    Require,
    /// Always encrypt; the certificate must be signed by the CA in `ca_file`. The host name is not checked.
    VerifyCa,
    /// Always encrypt; the certificate must be trusted (by `ca_file`, or the system without one) and name
    /// the host.
    VerifyFull,
}

/// A saved connection. It never holds the password: `secret_ref` points to the Keychain entry instead,
/// so deriving `Debug` and `Serialize` cannot leak a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionConfig {
    pub id: String,
    pub name: String,
    pub engine: EngineKind,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub database: Option<String>,
    #[serde(default)]
    pub tls: TlsMode,
    /// PEM file with the CA that signs the server certificate, for the verify modes.
    #[serde(default)]
    pub ca_file: Option<PathBuf>,
    /// The certificate and key Oxbow presents when the server asks for one, in every mode that uses TLS.
    /// Missing in files saved before client certificates existed.
    #[serde(default)]
    pub client_certificate: Option<ClientCertificate>,
    pub secret_ref: Option<String>,
    /// The SSH server to tunnel through, or `None` to reach the database directly. Missing in files saved
    /// before tunnels existed.
    #[serde(default)]
    pub ssh: Option<SshTunnelConfig>,
    /// How long a statement run from the editor or a script may take before the session stops it, in
    /// seconds. `None` (or 0) means no limit. Missing in files saved before the setting existed.
    #[serde(default)]
    pub query_timeout_seconds: Option<u32>,
    /// Opens every session in the engine's read-only mode and refuses statements that change data or the
    /// schema, or that would turn that mode off. Missing (false) in files saved before the setting existed.
    #[serde(default)]
    pub read_only: bool,
}

impl ConnectionConfig {
    /// The statement timeout as a duration; 0 counts as no timeout.
    pub fn query_timeout(&self) -> Option<std::time::Duration> {
        self.query_timeout_seconds
            .filter(|seconds| *seconds > 0)
            .map(|seconds| std::time::Duration::from_secs(u64::from(seconds)))
    }
}

/// A TLS client certificate: a PEM certificate (its chain may follow in the same file) and its PEM private key
/// (PKCS#8, PKCS#1 or SEC1, unencrypted). Both are paths, not secrets: the key stays in its file, like an SSH
/// key file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientCertificate {
    pub cert_file: PathBuf,
    pub key_file: PathBuf,
}

/// An SSH server the connection reaches the database through. `ConnectionConfig::host` and `port` stay the
/// database's address as the SSH server sees it (often `localhost`, or a private name), and they are also
/// the name TLS checks the database certificate against.
///
/// Like `ConnectionConfig`, it holds no secret: the SSH password or key passphrase lives in the secret
/// store under `secret_ref`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshTunnelConfig {
    pub host: String,
    #[serde(default = "default_ssh_port")]
    pub port: u16,
    pub user: String,
    pub auth: SshAuth,
    /// Set by the connection service when a password or passphrase is saved.
    #[serde(default)]
    pub secret_ref: Option<String>,
}

fn default_ssh_port() -> u16 {
    22
}

/// How Oxbow proves who it is to the SSH server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "method",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SshAuth {
    /// The secret is the user's password.
    Password,
    /// A private key file (OpenSSH, PKCS#8 or PEM); the secret, if any, is its passphrase.
    PrivateKey { key_file: PathBuf },
    /// The keys loaded in the running ssh-agent (`SSH_AUTH_SOCK`; on Windows, the OpenSSH agent or
    /// Pageant). No secret.
    Agent,
}

impl SshAuth {
    /// Whether two methods are the same kind, so a saved secret still means the same thing (a password is
    /// not a passphrase). The key file may change: its passphrase is still the one the user saved.
    pub fn same_kind(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }

    /// Whether this method can use a saved secret at all.
    pub fn takes_secret(&self) -> bool {
        !matches!(self, Self::Agent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mariadb_is_stored_in_camel_case_and_mysql_files_keep_reading() {
        assert_eq!(
            serde_json::to_string(&EngineKind::MariaDb).unwrap(),
            "\"mariaDb\""
        );
        let saved: EngineKind = serde_json::from_str("\"mySql\"").unwrap();
        assert_eq!(saved, EngineKind::MySql);
    }

    #[test]
    fn a_connection_saved_before_tunnels_reads_without_one() {
        let json = r#"{"id":"c1","name":"Old","engine":"postgres","host":"db","port":5432,"user":"app",
            "database":null,"tls":"prefer","caFile":null,"secretRef":"connection:c1"}"#;

        let config: ConnectionConfig = serde_json::from_str(json).unwrap();

        assert_eq!(config.ssh, None);
        assert_eq!(config.client_certificate, None);
        assert_eq!(config.query_timeout_seconds, None);
        assert_eq!(config.query_timeout(), None);
        assert!(!config.read_only);
        assert_eq!(config.secret_ref.as_deref(), Some("connection:c1"));
    }

    #[test]
    fn a_tunnel_round_trips_with_its_auth_method_tagged() {
        let ssh = SshTunnelConfig {
            host: "bastion.example.com".into(),
            port: 2222,
            user: "deploy".into(),
            auth: SshAuth::PrivateKey {
                key_file: "/Users/me/.ssh/id_ed25519".into(),
            },
            secret_ref: None,
        };

        let json = serde_json::to_value(&ssh).unwrap();

        assert_eq!(
            json["auth"],
            serde_json::json!({ "method": "privateKey", "keyFile": "/Users/me/.ssh/id_ed25519" })
        );
        assert_eq!(
            serde_json::from_value::<SshTunnelConfig>(json).unwrap(),
            ssh
        );
    }

    #[test]
    fn the_query_timeout_reads_in_seconds_and_zero_means_none() {
        let json = r#"{"id":"c1","name":"N","engine":"mySql","host":"db","port":3306,"user":"app",
            "database":null,"secretRef":null,"queryTimeoutSeconds":45}"#;
        let mut config: ConnectionConfig = serde_json::from_str(json).unwrap();

        assert_eq!(
            config.query_timeout(),
            Some(std::time::Duration::from_secs(45))
        );
        assert_eq!(
            serde_json::to_value(&config).unwrap()["queryTimeoutSeconds"],
            45
        );

        config.query_timeout_seconds = Some(0);
        assert_eq!(config.query_timeout(), None);
    }

    #[test]
    fn a_client_certificate_round_trips_as_two_paths() {
        let json = r#"{"id":"c1","name":"N","engine":"postgres","host":"db","port":5432,"user":"app",
            "database":null,"tls":"require","secretRef":null,
            "clientCertificate":{"certFile":"/certs/app.crt","keyFile":"/certs/app.key"}}"#;

        let config: ConnectionConfig = serde_json::from_str(json).unwrap();

        assert_eq!(
            config.client_certificate,
            Some(ClientCertificate {
                cert_file: "/certs/app.crt".into(),
                key_file: "/certs/app.key".into(),
            })
        );
        assert_eq!(
            serde_json::to_value(&config).unwrap()["clientCertificate"],
            serde_json::json!({ "certFile": "/certs/app.crt", "keyFile": "/certs/app.key" })
        );
    }

    #[test]
    fn the_ssh_port_defaults_to_22() {
        let json = r#"{"host":"bastion","user":"deploy","auth":{"method":"agent"}}"#;

        let ssh: SshTunnelConfig = serde_json::from_str(json).unwrap();

        assert_eq!(ssh.port, 22);
        assert_eq!(ssh.auth, SshAuth::Agent);
    }

    #[test]
    fn a_password_and_a_key_passphrase_are_different_kinds_of_secret() {
        let key = SshAuth::PrivateKey {
            key_file: "a".into(),
        };
        let other_key = SshAuth::PrivateKey {
            key_file: "b".into(),
        };

        assert!(key.same_kind(&other_key));
        assert!(!key.same_kind(&SshAuth::Password));
        assert!(!SshAuth::Agent.takes_secret());
    }
}
