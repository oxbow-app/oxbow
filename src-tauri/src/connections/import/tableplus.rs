//! TablePlus on macOS keeps its connections in `Connections.plist`, an array with one dictionary per
//! connection, and their passwords in the Keychain under its own entries, which Oxbow does not read.
//!
//! The file's keys are not documented. These are the ones TablePlus has been seen to write
//! (`ConnectionName`, `Driver`, `DatabaseHost`, …); a key is matched without regard to case, and a file
//! whose shape is unknown is reported as unreadable instead of guessed at.

use std::path::Path;

use plist::{Dictionary, Value};

use crate::connections::import::locations::file_name;
use crate::connections::import::{
    FoundConnection, ImportSource, PasswordState, SourceNote, SourceReport, SourceScan,
};
use crate::domain::{EngineKind, SshAuth, SshTunnelConfig};

const SOURCE: ImportSource = ImportSource::TablePlus;

pub fn scan(path: &Path) -> SourceScan {
    if !path.is_file() {
        return SourceScan::absent(SOURCE);
    }
    let mut report = SourceReport::present(SOURCE);
    let Some(entries) = Value::from_file(path).ok().and_then(Value::into_array) else {
        report.note(SourceNote::Unreadable {
            file: file_name(path),
        });
        return SourceScan {
            report,
            found: Vec::new(),
        };
    };
    let mut found = Vec::new();
    let mut unsupported = 0;
    for (index, entry) in entries.iter().enumerate() {
        let Some(entry) = entry.as_dictionary() else {
            continue;
        };
        match to_found(index, entry) {
            Some(connection) => found.push(connection),
            None => unsupported += 1,
        }
    }
    if unsupported > 0 {
        report.note(SourceNote::UnsupportedEngines { count: unsupported });
    }
    if found
        .iter()
        .any(|connection: &FoundConnection| connection.password == PasswordState::Unreadable)
    {
        report.note(SourceNote::PasswordsUnreadable);
    }
    SourceScan { report, found }
}

fn to_found(index: usize, entry: &Dictionary) -> Option<FoundConnection> {
    let engine = engine_of(&text(entry, &["Driver", "DriverName"])?)?;
    let id = text(entry, &["ID"]).unwrap_or_else(|| index.to_string());
    let name = text(entry, &["ConnectionName", "Name"])
        .unwrap_or_else(|| format!("Connection {}", index + 1));
    let mut found = FoundConnection::new(SOURCE, format!("tableplus:{id}"), name, engine);
    if engine == EngineKind::Sqlite {
        found.config.database = text(entry, &["DatabasePath", "DatabaseHost", "DatabaseName"]);
        return Some(found);
    }
    found.config.host = text(entry, &["DatabaseHost"]).unwrap_or_else(|| "localhost".into());
    if let Some(port) = text(entry, &["DatabasePort"]).and_then(|port| port.parse().ok()) {
        found.config.port = port;
    }
    found.config.user = text(entry, &["DatabaseUser"]).unwrap_or_default();
    found.config.database = text(entry, &["DatabaseName"]);
    found.password = PasswordState::Unreadable;
    if flag(entry, &["isOverSSH", "OverSSH"]) {
        found.config.ssh = ssh_of(entry);
    }
    Some(found)
}

fn engine_of(driver: &str) -> Option<EngineKind> {
    match driver.to_ascii_lowercase().as_str() {
        "postgresql" | "postgres" => Some(EngineKind::Postgres),
        "mysql" => Some(EngineKind::MySql),
        "mariadb" => Some(EngineKind::MariaDb),
        "sqlite" => Some(EngineKind::Sqlite),
        _ => None,
    }
}

fn ssh_of(entry: &Dictionary) -> Option<SshTunnelConfig> {
    let host = text(entry, &["ServerAddress", "SSHHost"])?;
    let key_file = text(
        entry,
        &[
            "ServerPrivateKeyName",
            "PrivateKeyPath",
            "SSHPrivateKeyPath",
        ],
    );
    let auth = match key_file {
        Some(key_file) if flag(entry, &["isUsePrivateKey", "UsePrivateKey"]) => {
            SshAuth::PrivateKey {
                key_file: key_file.into(),
            }
        }
        _ => SshAuth::Password,
    };
    Some(SshTunnelConfig {
        host,
        port: text(entry, &["ServerPort", "SSHPort"])
            .and_then(|port| port.parse().ok())
            .unwrap_or(22),
        user: text(entry, &["ServerUser", "SSHUser"]).unwrap_or_default(),
        auth,
        secret_ref: None,
    })
}

/// The first of `keys` (matched without regard to case) holding a non-empty string or a number.
fn text(entry: &Dictionary, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| match value(entry, key)? {
        Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_owned()),
        Value::Integer(number) => Some(number.to_string()),
        _ => None,
    })
}

fn flag(entry: &Dictionary, keys: &[&str]) -> bool {
    keys.iter().any(|key| match value(entry, key) {
        Some(Value::Boolean(flag)) => *flag,
        Some(Value::Integer(number)) => number.as_unsigned() == Some(1),
        Some(Value::String(text)) => {
            matches!(text.to_ascii_lowercase().as_str(), "1" | "true" | "yes")
        }
        _ => false,
    })
}

fn value<'a>(entry: &'a Dictionary, key: &str) -> Option<&'a Value> {
    entry
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, value)| value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dictionary(pairs: &[(&str, Value)]) -> Value {
        Value::Dictionary(
            pairs
                .iter()
                .map(|(key, value)| ((*key).to_owned(), value.clone()))
                .collect(),
        )
    }

    fn string(text: &str) -> Value {
        Value::String(text.into())
    }

    fn scan_entries(entries: Vec<Value>) -> SourceScan {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Connections.plist");
        Value::Array(entries).to_file_xml(&path).unwrap();
        scan(&path)
    }

    #[test]
    fn connections_come_with_their_tunnel_and_without_passwords() {
        let scan = scan_entries(vec![
            dictionary(&[
                ("ID", string("A1")),
                ("ConnectionName", string("Production")),
                ("Driver", string("PostgreSQL")),
                ("DatabaseHost", string("db.internal")),
                ("DatabasePort", string("5433")),
                ("DatabaseUser", string("app")),
                ("DatabaseName", string("shop")),
                ("isOverSSH", Value::Boolean(true)),
                ("ServerAddress", string("bastion.example.com")),
                ("ServerPort", Value::Integer(2222.into())),
                ("ServerUser", string("deploy")),
            ]),
            dictionary(&[
                ("ConnectionName", string("Cache")),
                ("Driver", string("Redis")),
            ]),
            dictionary(&[
                ("ConnectionName", string("Local")),
                ("Driver", string("SQLite")),
                ("DatabasePath", string("/data/app.db")),
            ]),
        ]);

        let [production, local] = scan.found.as_slice() else {
            panic!("two connections: {:?}", scan.found);
        };
        assert_eq!(production.key, "tableplus:A1");
        assert_eq!(production.config.port, 5433);
        assert_eq!(production.password, PasswordState::Unreadable);
        let ssh = production.config.ssh.as_ref().unwrap();
        assert_eq!(
            (ssh.host.as_str(), ssh.port, ssh.user.as_str()),
            ("bastion.example.com", 2222, "deploy")
        );
        assert_eq!(local.config.database.as_deref(), Some("/data/app.db"));
        assert!(
            scan.report
                .notes
                .contains(&SourceNote::UnsupportedEngines { count: 1 })
        );
        assert!(scan.report.notes.contains(&SourceNote::PasswordsUnreadable));
    }

    #[test]
    fn a_file_of_another_shape_is_reported_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Connections.plist");
        std::fs::write(&path, "not a plist").unwrap();

        let scan = scan(&path);

        assert!(scan.found.is_empty());
        assert_eq!(
            scan.report.notes,
            vec![SourceNote::Unreadable {
                file: "Connections.plist".into()
            }]
        );
    }
}
