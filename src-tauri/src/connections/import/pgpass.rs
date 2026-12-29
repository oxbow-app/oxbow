//! PostgreSQL's password file (`hostname:port:database:username:password` per line, libpq's format).

use std::path::Path;

use crate::connections::import::found::default_port;
use crate::connections::import::{FoundConnection, ImportSource, SourceReport, SourceScan};
use crate::domain::EngineKind;

const SOURCE: ImportSource = ImportSource::PgPass;
const WILDCARD: &str = "*";

/// One line of the file, unescaped. `*` matches anything in the first four fields.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    host: String,
    port: String,
    database: String,
    user: String,
    password: String,
}

/// The connections of the password file at `path`, one per line that names a host and a user. Lines with `*`
/// as the host or the user match many servers or users, so they say nothing to connect to and are skipped,
/// and so are Unix socket directories (a host starting with `/`). A `*` port is the default one, and a `*`
/// database none.
pub fn scan(path: &Path) -> SourceScan {
    let Ok(text) = std::fs::read_to_string(path) else {
        return SourceScan::absent(SOURCE);
    };
    let found = text
        .lines()
        .filter_map(parse_line)
        .filter_map(to_found)
        .enumerate()
        .map(|(index, found)| FoundConnection {
            key: format!("pgpass:{index}"),
            ..found
        })
        .collect();
    SourceScan {
        report: SourceReport::present(SOURCE),
        found,
    }
}

fn to_found(entry: Entry) -> Option<FoundConnection> {
    if entry.host == WILDCARD || entry.user == WILDCARD || entry.host.starts_with('/') {
        return None;
    }
    let port = if entry.port == WILDCARD {
        default_port(EngineKind::Postgres)
    } else {
        entry.port.parse().ok()?
    };
    let database = (entry.database != WILDCARD).then_some(entry.database);
    let name = match &database {
        Some(database) => format!("{database} on {}", entry.host),
        None => format!("{}@{}", entry.user, entry.host),
    };
    let mut found = FoundConnection::new(SOURCE, String::new(), name, EngineKind::Postgres)
        .with_password(Some(entry.password));
    found.config.host = entry.host;
    found.config.port = port;
    found.config.user = entry.user;
    found.config.database = database;
    Some(found)
}

/// Splits a line on its first four unescaped colons; `\:` and `\\` stand for `:` and `\`. Comments, blank
/// lines and lines with fewer than five fields give nothing, as in libpq.
fn parse_line(line: &str) -> Option<Entry> {
    let line = line.trim_end_matches('\r');
    if line.trim().is_empty() || line.starts_with('#') {
        return None;
    }
    let mut fields: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars();
    while let Some(char) = chars.next() {
        match char {
            '\\' => current.extend(chars.next()),
            ':' if fields.len() < 4 => fields.push(std::mem::take(&mut current)),
            _ => current.push(char),
        }
    }
    fields.push(current);
    let [host, port, database, user, password] = <[String; 5]>::try_from(fields).ok()?;
    Some(Entry {
        host,
        port,
        database,
        user,
        password,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::import::PasswordState;

    fn scan_text(text: &str) -> SourceScan {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".pgpass");
        std::fs::write(&path, text).unwrap();
        scan(&path)
    }

    #[test]
    fn each_line_with_a_host_and_a_user_is_a_connection_with_its_password() {
        let scan =
            scan_text("# mine\ndb.example.com:5433:shop:app:s3cret\n\nlocalhost:*:*:me:pw\n");

        assert!(scan.report.present);
        let [shop, local] = scan.found.as_slice() else {
            panic!("two connections: {:?}", scan.found);
        };
        assert_eq!(shop.config.name, "shop on db.example.com");
        assert_eq!(shop.config.port, 5433);
        assert_eq!(shop.config.database.as_deref(), Some("shop"));
        assert_eq!(shop.secret.as_deref(), Some("s3cret"));
        assert_eq!(shop.password, PasswordState::Included);
        assert_eq!(local.config.name, "me@localhost");
        assert_eq!(local.config.port, 5432);
        assert_eq!(local.config.database, None);
        assert_ne!(shop.key, local.key);
    }

    #[test]
    fn escaped_colons_and_backslashes_are_part_of_the_value() {
        let scan = scan_text(r"db:5432:app:user:pa\:ss\\word:tail");

        assert_eq!(scan.found[0].secret.as_deref(), Some(r"pa:ss\word:tail"));
    }

    #[test]
    fn wildcard_hosts_and_users_sockets_and_short_lines_are_skipped() {
        let scan =
            scan_text("*:*:*:app:pw\ndb:*:*:*:pw\n/var/run/postgresql:5432:*:me:pw\ndb:5432:app\n");

        assert!(scan.found.is_empty());
    }

    #[test]
    fn a_missing_file_is_an_absent_source() {
        let dir = tempfile::tempdir().unwrap();

        assert!(!scan(&dir.path().join(".pgpass")).report.present);
    }
}
