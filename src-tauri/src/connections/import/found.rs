use serde::Serialize;

use crate::connections::import::ImportSource;
use crate::domain::{ConnectionConfig, EngineKind, TlsMode};

/// A connection another app or file knows about, ready to be saved as an Oxbow connection.
///
/// `config` has no id yet (Import gives it one) and no secret references. The secrets the source gave stay in
/// the backend: they are skipped when this is sent to the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundConnection {
    /// Unique within one scan; the window sends it back to say which ones to import.
    pub key: String,
    pub source: ImportSource,
    pub config: ConnectionConfig,
    pub password: PasswordState,
    /// The name of a saved connection to the same database as the same user, if there is one.
    pub duplicate_of: Option<String>,
    #[serde(skip)]
    pub secret: Option<String>,
    /// The SSH password or key passphrase, when the source had one and the tunnel takes it.
    #[serde(skip)]
    pub ssh_secret: Option<String>,
}

/// Whether the import brings the connection's password along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PasswordState {
    /// The source had it, and it goes to the system credential store with the connection.
    Included,
    /// The source has no password for it (none saved, or none needed).
    None,
    /// The source keeps it where Oxbow cannot read it (another app's keychain entry, an encrypted file).
    Unreadable,
}

impl FoundConnection {
    /// A connection from `source` with only what every engine has; the importers fill in the rest.
    pub fn new(source: ImportSource, key: String, name: String, engine: EngineKind) -> Self {
        Self {
            key,
            source,
            config: ConnectionConfig {
                id: String::new(),
                name,
                engine,
                host: String::new(),
                port: default_port(engine),
                user: String::new(),
                database: None,
                tls: TlsMode::default(),
                ca_file: None,
                client_certificate: None,
                secret_ref: None,
                ssh: None,
                query_timeout_seconds: None,
                read_only: false,
            },
            password: PasswordState::None,
            duplicate_of: None,
            secret: None,
            ssh_secret: None,
        }
    }

    /// Sets the password and what the window says about it: an empty one counts as none.
    pub fn with_password(mut self, password: Option<String>) -> Self {
        let password = password.filter(|password| !password.is_empty());
        self.password = if password.is_some() {
            PasswordState::Included
        } else {
            PasswordState::None
        };
        self.secret = password;
        self
    }
}

/// The port an engine listens on unless told otherwise; 0 for a file.
pub fn default_port(engine: EngineKind) -> u16 {
    match engine {
        EngineKind::Postgres => 5432,
        EngineKind::MySql | EngineKind::MariaDb => 3306,
        EngineKind::Sqlite => 0,
    }
}
