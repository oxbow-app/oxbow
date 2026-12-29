//! MySQL's option file (`~/.my.cnf`): INI groups whose options the `mysql` client reads.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::connections::import::{FoundConnection, ImportSource, SourceReport, SourceScan};
use crate::domain::{ClientCertificate, EngineKind, TlsMode};

const SOURCE: ImportSource = ImportSource::MyCnf;
/// How deep `!include` may nest, so a file that includes itself ends.
const MAX_INCLUDE_DEPTH: usize = 10;

/// The groups the `mysql` and `mariadb` clients read, in the order they read them (a later value wins).
const CLIENT_GROUPS: [&str; 5] = [
    "client",
    "client-server",
    "client-mariadb",
    "mysql",
    "mariadb-client",
];
/// Groups only MariaDB's clients read: a file with them is for MariaDB.
const MARIADB_GROUPS: [&str; 2] = ["client-mariadb", "mariadb-client"];

/// The options of one file, by group (lower case) and option (lower case, `_` as `-`), with its includes read.
type Groups = HashMap<String, HashMap<String, String>>;

/// The connection the client groups of the option file at `path` describe, if they name a host, a user or a
/// password. Without a user it is `login_name`, as the `mysql` client does. On Unix a file anyone can write
/// is ignored, as MySQL ignores it.
pub fn scan(path: &Path, login_name: Option<&str>) -> SourceScan {
    if !path.is_file() {
        return SourceScan::absent(SOURCE);
    }
    let mut report = SourceReport::present(SOURCE);
    if world_writable(path) {
        report.note(super::SourceNote::Unreadable {
            file: super::locations::file_name(path),
        });
        return SourceScan {
            report,
            found: Vec::new(),
        };
    }
    let mut groups = Groups::new();
    read_file(path, &mut groups, 0);
    let found = to_found(&groups, login_name).into_iter().collect();
    SourceScan { report, found }
}

fn to_found(groups: &Groups, login_name: Option<&str>) -> Option<FoundConnection> {
    let mut options: HashMap<&str, &str> = HashMap::new();
    for group in CLIENT_GROUPS {
        for (option, value) in groups.get(group).into_iter().flatten() {
            options.insert(option, value);
        }
    }
    if !["host", "user", "password"]
        .iter()
        .any(|option| options.contains_key(option))
    {
        return None;
    }
    let engine = if MARIADB_GROUPS
        .iter()
        .any(|group| groups.contains_key(*group))
    {
        EngineKind::MariaDb
    } else {
        EngineKind::MySql
    };
    let host = options.get("host").copied().unwrap_or("localhost");
    let user = options
        .get("user")
        .copied()
        .or(login_name)
        .unwrap_or_default();
    let name = format!("{user}@{host}");
    let mut found = FoundConnection::new(SOURCE, "my-cnf:0".into(), name, engine).with_password(
        options
            .get("password")
            .map(|password| (*password).to_owned()),
    );
    found.config.host = host.to_owned();
    found.config.user = user.to_owned();
    if let Some(port) = options.get("port").and_then(|port| port.parse().ok()) {
        found.config.port = port;
    }
    found.config.database = options
        .get("database")
        .map(|database| (*database).to_owned());
    found.config.tls = tls_mode(&options);
    found.config.ca_file = options.get("ssl-ca").map(PathBuf::from);
    if let (Some(cert), Some(key)) = (options.get("ssl-cert"), options.get("ssl-key")) {
        found.config.client_certificate = Some(ClientCertificate {
            cert_file: cert.into(),
            key_file: key.into(),
        });
    }
    Some(found)
}

/// `ssl-mode` in MySQL's words, or the older `ssl` switch.
fn tls_mode(options: &HashMap<&str, &str>) -> TlsMode {
    if let Some(mode) = options.get("ssl-mode") {
        return match mode.to_ascii_uppercase().as_str() {
            "DISABLED" => TlsMode::Disable,
            "REQUIRED" => TlsMode::Require,
            "VERIFY_CA" => TlsMode::VerifyCa,
            "VERIFY_IDENTITY" => TlsMode::VerifyFull,
            _ => TlsMode::Prefer,
        };
    }
    match options.get("ssl").map(|value| value.to_ascii_lowercase()) {
        Some(value) if matches!(value.as_str(), "0" | "off" | "false") => TlsMode::Disable,
        Some(_) => TlsMode::Require,
        None => TlsMode::Prefer,
    }
}

/// Reads the options of `path` into `groups`, following `!include` and `!includedir`. A file that cannot
/// be read adds nothing.
fn read_file(path: &Path, groups: &mut Groups, depth: usize) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let mut group = String::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(included) = line.strip_prefix("!includedir") {
            if depth < MAX_INCLUDE_DEPTH {
                read_dir(Path::new(included.trim()), groups, depth + 1);
            }
            continue;
        }
        if let Some(included) = line.strip_prefix("!include") {
            if depth < MAX_INCLUDE_DEPTH {
                read_file(Path::new(included.trim()), groups, depth + 1);
            }
            continue;
        }
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            group = name.trim().to_ascii_lowercase();
            continue;
        }
        let (option, value) = line.split_once('=').unwrap_or((line, ""));
        let option = option.trim().to_ascii_lowercase().replace('_', "-");
        groups
            .entry(group.clone())
            .or_default()
            .insert(option, unquote(value.trim()));
    }
}

/// The `.cnf` files of `dir` (and `.ini` on Windows) in name order, as the client reads them.
fn read_dir(dir: &Path, groups: &mut Groups, depth: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().is_some_and(|extension| {
                extension == "cnf" || (cfg!(windows) && extension == "ini")
            })
        })
        .collect();
    files.sort();
    for file in files {
        read_file(&file, groups, depth);
    }
}

/// A value without its quotes, escapes or trailing comment. Inside quotes a `#` is text; outside, it starts
/// a comment. `\n`, `\t`, `\r`, `\b`, `\s` and `\\` are the client's escapes.
fn unquote(value: &str) -> String {
    let mut chars = value.chars().peekable();
    let quote = chars.next_if(|char| *char == '"' || *char == '\'');
    let mut out = String::new();
    while let Some(char) = chars.next() {
        match char {
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('b') => out.push('\u{8}'),
                Some('s') => out.push(' '),
                Some(other) => out.push(other),
                None => out.push('\\'),
            },
            _ if Some(char) == quote => return out,
            '#' if quote.is_none() => break,
            _ => out.push(char),
        }
    }
    out.trim_end().to_owned()
}

#[cfg(unix)]
fn world_writable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|metadata| metadata.permissions().mode() & 0o002 != 0)
}

#[cfg(not(unix))]
fn world_writable(_path: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::import::PasswordState;

    fn scan_text(text: &str) -> SourceScan {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".my.cnf");
        std::fs::write(&path, text).unwrap();
        scan(&path, Some("login"))
    }

    #[test]
    fn the_client_groups_make_one_connection_with_the_last_value_winning() {
        let scan = scan_text(
            "[client]\nuser = app\npassword = \"p#ss word\" # mine\nhost=db.example.com\n\
             [mysqldump]\nuser=dumper\n[mysql]\nport=3307\ndatabase=shop\nhost = replica.example.com\n",
        );

        let [found] = scan.found.as_slice() else {
            panic!("one connection: {:?}", scan.found);
        };
        assert_eq!(found.config.engine, EngineKind::MySql);
        assert_eq!(found.config.user, "app");
        assert_eq!(found.config.host, "replica.example.com");
        assert_eq!(found.config.port, 3307);
        assert_eq!(found.config.database.as_deref(), Some("shop"));
        assert_eq!(found.secret.as_deref(), Some("p#ss word"));
        assert_eq!(found.password, PasswordState::Included);
    }

    #[test]
    fn without_a_user_the_login_name_is_used() {
        let scan = scan_text("[client]\npassword=secret\n");

        assert_eq!(scan.found[0].config.user, "login");
        assert_eq!(scan.found[0].config.host, "localhost");
    }

    #[test]
    fn mariadb_groups_mean_mariadb_and_ssl_options_carry_over() {
        let scan = scan_text(
            "[client-mariadb]\nuser=app\nssl_mode=VERIFY_IDENTITY\nssl-ca=/certs/ca.pem\n\
             ssl-cert=/certs/app.crt\nssl-key=/certs/app.key\n",
        );

        let found = &scan.found[0];
        assert_eq!(found.config.engine, EngineKind::MariaDb);
        assert_eq!(found.config.tls, TlsMode::VerifyFull);
        assert_eq!(found.config.ca_file, Some(PathBuf::from("/certs/ca.pem")));
        assert!(found.config.client_certificate.is_some());
        assert_eq!(found.password, PasswordState::None);
    }

    #[test]
    fn includes_are_followed() {
        let dir = tempfile::tempdir().unwrap();
        let extra = dir.path().join("conf.d");
        std::fs::create_dir(&extra).unwrap();
        std::fs::write(extra.join("a.cnf"), "[client]\nuser=included\n").unwrap();
        std::fs::write(extra.join("ignored.txt"), "[client]\nuser=no\n").unwrap();
        let more = dir.path().join("more.cnf");
        std::fs::write(&more, "[client]\nhost=more.example.com\n").unwrap();
        let path = dir.path().join(".my.cnf");
        std::fs::write(
            &path,
            format!(
                "!includedir {}\n!include {}\n",
                extra.display(),
                more.display()
            ),
        )
        .unwrap();

        let found = &scan(&path, None).found[0];

        assert_eq!(found.config.user, "included");
        assert_eq!(found.config.host, "more.example.com");
    }

    #[test]
    fn a_file_without_client_options_has_no_connection() {
        assert!(scan_text("[mysqld]\nport=3306\n").found.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_file_anyone_can_write_is_ignored() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".my.cnf");
        std::fs::write(&path, "[client]\nuser=app\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).unwrap();

        let scan = scan(&path, None);

        assert!(scan.found.is_empty());
        assert_eq!(scan.report.notes.len(), 1);
    }
}
