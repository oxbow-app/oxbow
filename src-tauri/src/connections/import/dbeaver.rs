//! DBeaver: each project of its workspace keeps its connections in `.dbeaver/data-sources*.json` and their
//! credentials, encrypted, in `.dbeaver/credentials-config.json`.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::connections::import::dbeaver_credentials::{self, Credentials, ProjectCredentials};
use crate::connections::import::jdbc_url::{self, JdbcUrl};
use crate::connections::import::locations::{file_name, subfolders};
use crate::connections::import::{
    FoundConnection, ImportSource, PasswordState, SourceNote, SourceReport, SourceScan,
};
use crate::domain::{ClientCertificate, EngineKind, SshAuth, SshTunnelConfig, TlsMode};

const SOURCE: ImportSource = ImportSource::DBeaver;

/// The connections of every project in the DBeaver workspaces `workspaces`.
pub fn scan(workspaces: &[PathBuf]) -> SourceScan {
    let projects: Vec<PathBuf> = workspaces
        .iter()
        .flat_map(|workspace| subfolders(workspace))
        .map(|project| project.join(".dbeaver"))
        .filter(|config| config.is_dir())
        .collect();
    if projects.is_empty() {
        return SourceScan::absent(SOURCE);
    }
    let mut scan = SourceScan {
        report: SourceReport::present(SOURCE),
        found: Vec::new(),
    };
    let mut unsupported = 0;
    for project in &projects {
        unsupported += scan_project(project, &mut scan);
    }
    if unsupported > 0 {
        scan.report
            .note(SourceNote::UnsupportedEngines { count: unsupported });
    }
    scan
}

/// Adds the connections of one project's `.dbeaver` folder; returns how many were for engines Oxbow does
/// not support.
fn scan_project(config: &Path, scan: &mut SourceScan) -> usize {
    let credentials = read_credentials(config);
    let unreadable = credentials.is_none() && config.join("credentials-config.json").is_file();
    if unreadable {
        scan.report.note(SourceNote::PasswordsUnreadable);
    }
    let mut unsupported = 0;
    for file in data_source_files(config) {
        let Some(connections) = read_connections(&file) else {
            scan.report.note(SourceNote::Unreadable {
                file: file_name(&file),
            });
            continue;
        };
        for (id, connection) in &connections {
            let key = format!("dbeaver:{}:{id}", file.display());
            match to_found(key, id, connection, credentials.as_ref(), unreadable) {
                Some(found) => scan.found.push(found),
                None => unsupported += 1,
            }
        }
    }
    unsupported
}

/// `data-sources.json` and the `data-sources-*.json` files DBeaver also reads, in name order.
fn data_source_files(config: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(config) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            let name = file_name(path);
            name.starts_with("data-sources") && name.ends_with(".json")
        })
        .collect();
    files.sort();
    files
}

fn read_connections(file: &Path) -> Option<Map<String, Value>> {
    let bytes = std::fs::read(file).ok()?;
    let json: Value = serde_json::from_slice(&bytes).ok()?;
    match json.get("connections") {
        Some(Value::Object(connections)) => Some(connections.clone()),
        None => Some(Map::new()),
        Some(_) => None,
    }
}

fn read_credentials(config: &Path) -> Option<ProjectCredentials> {
    let bytes = std::fs::read(config.join("credentials-config.json")).ok()?;
    dbeaver_credentials::read(&bytes)
}

/// The connection DBeaver saved as `id`; `None` for an engine Oxbow does not support.
fn to_found(
    key: String,
    id: &str,
    connection: &Value,
    credentials: Option<&ProjectCredentials>,
    unreadable: bool,
) -> Option<FoundConnection> {
    let configuration = connection.get("configuration").unwrap_or(&Value::Null);
    let url = text(configuration, "url").and_then(|url| jdbc_url::parse(&url));
    let engine = engine_of(connection).or(url.as_ref().map(|url| url.engine))?;
    let name = text(connection, "name").unwrap_or_else(|| id.to_owned());
    let mut found = FoundConnection::new(SOURCE, key, name, engine);
    fill_address(&mut found, configuration, url.as_ref());
    let saved = credentials.and_then(|credentials| credentials.database.get(id));
    fill_login(&mut found, connection, configuration, saved, unreadable);
    found.config.read_only = flag(connection, "read-only") || flag(configuration, "read-only");
    let handlers = configuration.get("handlers").and_then(Value::as_object);
    for handler in handlers.into_iter().flat_map(|handlers| handlers.iter()) {
        apply_handler(&mut found, handler, credentials.and_then(|c| c.ssh.get(id)));
    }
    Some(found)
}

/// PostgreSQL, MySQL, MariaDB and SQLite by DBeaver's provider and driver ids. Forks that speak an engine's
/// protocol but are other products (Redshift, Greenplum, CockroachDB) are left out.
fn engine_of(connection: &Value) -> Option<EngineKind> {
    let provider = text(connection, "provider")?.to_ascii_lowercase();
    let driver = text(connection, "driver")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let other = [
        "redshift",
        "greenplum",
        "cockroach",
        "yugabyte",
        "babelfish",
    ];
    if other.iter().any(|name| driver.contains(name)) {
        return None;
    }
    match provider.as_str() {
        "postgresql" => Some(EngineKind::Postgres),
        "mysql" if driver.contains("maria") => Some(EngineKind::MariaDb),
        "mysql" => Some(EngineKind::MySql),
        "mariadb" => Some(EngineKind::MariaDb),
        "sqlite" => Some(EngineKind::Sqlite),
        "generic" if driver.contains("sqlite") => Some(EngineKind::Sqlite),
        _ => None,
    }
}

/// Host, port and database from the manual fields, else from the URL. A SQLite database is its file.
fn fill_address(found: &mut FoundConnection, configuration: &Value, url: Option<&JdbcUrl>) {
    let manual = text(configuration, "configurationType").is_none_or(|kind| kind != "URL");
    let host = text(configuration, "host").filter(|_| manual);
    found.config.host = host
        .or_else(|| url.map(|url| url.host.clone()))
        .unwrap_or_default();
    let port = number(configuration, "port").filter(|_| manual);
    if let Some(port) = port.or_else(|| url.and_then(|url| url.port)) {
        found.config.port = port;
    }
    let database = text(configuration, "database").filter(|_| manual);
    found.config.database = database
        .or_else(|| url.and_then(|url| url.database.clone()))
        .filter(|database| !database.is_empty());
    if found.config.engine == EngineKind::Sqlite {
        found.config.host = String::new();
        found.config.port = 0;
    }
    if let Some(tls) = url.and_then(|url| url.tls) {
        found.config.tls = tls;
    }
}

/// The user and password: from the credentials file when it decrypted, else the user the configuration may
/// still hold. A connection saved without its password has none to bring; one whose credentials file did not
/// decrypt (`unreadable`) has one Oxbow cannot read.
fn fill_login(
    found: &mut FoundConnection,
    connection: &Value,
    configuration: &Value,
    saved: Option<&Credentials>,
    unreadable: bool,
) {
    let user = saved
        .and_then(|saved| saved.user.clone())
        .or_else(|| text(configuration, "user"));
    found.config.user = user.unwrap_or_default();
    let saves_password = connection
        .get("save-password")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if !saves_password || found.config.engine == EngineKind::Sqlite {
        return;
    }
    if unreadable {
        found.password = PasswordState::Unreadable;
        return;
    }
    let password = saved.and_then(|saved| saved.password.clone());
    *found = found.clone().with_password(password);
}

/// An SSH tunnel or TLS handler that is turned on.
fn apply_handler(
    found: &mut FoundConnection,
    (id, handler): (&String, &Value),
    ssh_credentials: Option<&Credentials>,
) {
    if !flag(handler, "enabled") {
        return;
    }
    let properties = handler.get("properties").unwrap_or(&Value::Null);
    if id.starts_with("ssh_tunnel") {
        apply_ssh(found, handler, properties, ssh_credentials);
        return;
    }
    if id.ends_with("_ssl") {
        apply_tls(found, properties);
    }
}

fn apply_ssh(
    found: &mut FoundConnection,
    handler: &Value,
    properties: &Value,
    credentials: Option<&Credentials>,
) {
    let Some(host) = first_text(properties, &["host", "sshHost"]) else {
        return;
    };
    let auth = match first_text(properties, &["authType"]).as_deref() {
        Some("PUBLIC_KEY") => SshAuth::PrivateKey {
            key_file: first_text(properties, &["keyPath", "key-path"])
                .unwrap_or_default()
                .into(),
        },
        Some("AGENT") => SshAuth::Agent,
        _ => SshAuth::Password,
    };
    let user = credentials
        .and_then(|credentials| credentials.user.clone())
        .or_else(|| first_text(properties, &["user", "sshUser"]))
        .unwrap_or_default();
    let saves_password = handler
        .get("save-password")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if auth.takes_secret() && saves_password {
        found.ssh_secret = credentials.and_then(|credentials| credentials.password.clone());
    }
    found.config.ssh = Some(SshTunnelConfig {
        host,
        port: first_number(properties, &["port", "sshPort"]).unwrap_or(22),
        user,
        auth,
        secret_ref: None,
    });
}

/// PostgreSQL's handler has `sslMode` in libpq's words; MySQL's has `ssl.require` and `ssl.verify.server`.
fn apply_tls(found: &mut FoundConnection, properties: &Value) {
    let mode =
        first_text(properties, &["sslMode", "ssl.mode"]).and_then(|mode| jdbc_url::tls_mode(&mode));
    let required = flag(properties, "ssl.require") || flag(properties, "requireSSL");
    let verified =
        flag(properties, "ssl.verify.server") || flag(properties, "verifyServerCertificate");
    found.config.tls = match (mode, verified, required) {
        (Some(mode), _, _) => mode,
        (None, true, _) => TlsMode::VerifyFull,
        (None, false, true) => TlsMode::Require,
        (None, false, false) => TlsMode::Prefer,
    };
    found.config.ca_file =
        first_text(properties, &["ssl.ca.cert", "sslRootCert", "ssl.ca"]).map(Into::into);
    let cert = first_text(properties, &["ssl.client.cert", "sslCert"]);
    let key = first_text(properties, &["ssl.client.key", "sslKey"]);
    if let (Some(cert), Some(key)) = (cert, key) {
        found.config.client_certificate = Some(ClientCertificate {
            cert_file: cert.into(),
            key_file: key.into(),
        });
    }
}

/// A non-empty string, or a number written as one.
fn text(value: &Value, key: &str) -> Option<String> {
    match value.get(key)? {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn first_text(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| text(value, key))
}

/// A port, written as a number or a string.
fn number(value: &Value, key: &str) -> Option<u16> {
    text(value, key)?.parse().ok()
}

fn first_number(value: &Value, keys: &[&str]) -> Option<u16> {
    keys.iter().find_map(|key| number(value, key))
}

/// `true` or `"true"`.
fn flag(value: &Value, key: &str) -> bool {
    match value.get(key) {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(text)) => text.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA_SOURCES: &str = r#"{
      "folders": {},
      "connections": {
        "postgres-jdbc-1": {
          "provider": "postgresql", "driver": "postgres-jdbc", "name": "Production",
          "save-password": true, "read-only": true,
          "configuration": {
            "host": "db.example.com", "port": "5433", "database": "shop", "url": "jdbc:postgresql://db.example.com:5433/shop",
            "configurationType": "MANUAL", "type": "prod",
            "handlers": {
              "ssh_tunnel": { "type": "TUNNEL", "enabled": true, "save-password": true,
                "properties": { "host": "bastion.example.com", "port": 2222, "authType": "PASSWORD" } },
              "postgre_ssl": { "type": "CONFIG", "enabled": true,
                "properties": { "sslMode": "verify-full", "ssl.ca.cert": "/certs/ca.pem" } }
            }
          }
        },
        "mysql8-2": {
          "provider": "mysql", "driver": "mariaDB", "name": "Shop by URL", "save-password": false,
          "configuration": { "url": "jdbc:mariadb://localhost:3307/shop", "configurationType": "URL", "user": "root" }
        },
        "sqlite-3": {
          "provider": "generic", "driver": "sqlite_jdbc", "name": "Local file",
          "configuration": { "database": "/data/app.db", "url": "jdbc:sqlite:/data/app.db" }
        },
        "oracle-4": { "provider": "oracle", "driver": "oracle_thin", "name": "Legacy", "configuration": {} }
      }
    }"#;

    fn workspace(credentials: Option<Vec<u8>>) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().join("workspace6");
        let config = workspace.join("General").join(".dbeaver");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("data-sources.json"), DATA_SOURCES).unwrap();
        if let Some(bytes) = credentials {
            std::fs::write(config.join("credentials-config.json"), bytes).unwrap();
        }
        (dir, workspace)
    }

    fn named<'a>(scan: &'a SourceScan, name: &str) -> &'a FoundConnection {
        scan.found
            .iter()
            .find(|found| found.config.name == name)
            .unwrap_or_else(|| panic!("no {name} in {:?}", scan.found))
    }

    #[test]
    fn connections_come_with_their_tunnel_tls_and_decrypted_credentials() {
        let credentials = dbeaver_credentials::encrypt(
            r##"{"postgres-jdbc-1":{"#connection":{"user":"app","password":"s3cret"},
                 "network/ssh_tunnel":{"user":"deploy","password":"tunnel"}}}"##,
        );
        let (_dir, workspace) = workspace(Some(credentials));

        let scan = scan(&[workspace]);

        let production = named(&scan, "Production");
        assert_eq!(production.config.engine, EngineKind::Postgres);
        assert_eq!(production.config.host, "db.example.com");
        assert_eq!(production.config.port, 5433);
        assert_eq!(production.config.user, "app");
        assert_eq!(production.secret.as_deref(), Some("s3cret"));
        assert!(production.config.read_only);
        assert_eq!(production.config.tls, TlsMode::VerifyFull);
        assert_eq!(
            production.config.ca_file,
            Some(PathBuf::from("/certs/ca.pem"))
        );
        let ssh = production.config.ssh.as_ref().unwrap();
        assert_eq!(
            (ssh.host.as_str(), ssh.port, ssh.user.as_str()),
            ("bastion.example.com", 2222, "deploy")
        );
        assert_eq!(production.ssh_secret.as_deref(), Some("tunnel"));
        assert_eq!(
            scan.report.notes,
            vec![SourceNote::UnsupportedEngines { count: 1 }]
        );
    }

    #[test]
    fn url_connections_and_files_are_read_and_unsaved_passwords_are_none() {
        let (_dir, workspace) = workspace(None);

        let scan = scan(&[workspace]);

        let by_url = named(&scan, "Shop by URL");
        assert_eq!(by_url.config.engine, EngineKind::MariaDb);
        assert_eq!(
            (by_url.config.host.as_str(), by_url.config.port),
            ("localhost", 3307)
        );
        assert_eq!(by_url.config.user, "root");
        assert_eq!(by_url.password, PasswordState::None);
        let file = named(&scan, "Local file");
        assert_eq!(file.config.engine, EngineKind::Sqlite);
        assert_eq!(file.config.database.as_deref(), Some("/data/app.db"));
    }

    #[test]
    fn credentials_that_do_not_decrypt_leave_the_passwords_out_and_say_so() {
        let (_dir, workspace) = workspace(Some(vec![3; 48]));

        let scan = scan(&[workspace]);

        assert_eq!(
            named(&scan, "Production").password,
            PasswordState::Unreadable
        );
        assert!(scan.report.notes.contains(&SourceNote::PasswordsUnreadable));
    }

    #[test]
    fn a_missing_workspace_is_an_absent_source() {
        let dir = tempfile::tempdir().unwrap();

        assert!(!scan(&[dir.path().join("nothing")]).report.present);
    }
}
