//! JDBC URLs, which DBeaver and DataGrip keep for each connection.

use crate::domain::{EngineKind, TlsMode};

/// What a JDBC URL says about a connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JdbcUrl {
    pub engine: EngineKind,
    pub host: String,
    pub port: Option<u16>,
    /// The database, or the file of a SQLite URL.
    pub database: Option<String>,
    pub user: Option<String>,
    pub tls: Option<TlsMode>,
}

/// Reads `jdbc:postgresql://host:port/db?…`, `jdbc:mysql://…`, `jdbc:mariadb://…` and `jdbc:sqlite:path`.
/// Only the first host of a list counts. Anything else (another engine, no host) gives `None`.
pub fn parse(url: &str) -> Option<JdbcUrl> {
    let rest = url.trim().strip_prefix("jdbc:")?;
    if let Some(path) = rest.strip_prefix("sqlite:") {
        let path = path.split('?').next().unwrap_or_default();
        return (!path.is_empty()).then(|| JdbcUrl {
            engine: EngineKind::Sqlite,
            host: String::new(),
            port: None,
            database: Some(path.to_owned()),
            user: None,
            tls: None,
        });
    }
    let (scheme, rest) = rest.split_once("://")?;
    let engine = match scheme {
        "postgresql" => EngineKind::Postgres,
        "mysql" => EngineKind::MySql,
        "mariadb" => EngineKind::MariaDb,
        _ => return None,
    };
    let (address, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (hosts, database) = address.split_once('/').unwrap_or((address, ""));
    let first = hosts.split(',').next().unwrap_or_default();
    let (host, port) = split_port(first);
    if host.is_empty() {
        return None;
    }
    let parameters: Vec<(&str, &str)> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .collect();
    let parameter = |name: &str| {
        parameters
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| *value)
    };
    Some(JdbcUrl {
        engine,
        host: host.to_owned(),
        port,
        database: (!database.is_empty()).then(|| database.to_owned()),
        user: parameter("user").map(ToOwned::to_owned),
        tls: parameter("sslmode")
            .or(parameter("sslMode"))
            .and_then(tls_mode),
    })
}

/// `host:port`, `host` or `[v6]:port`.
fn split_port(address: &str) -> (&str, Option<u16>) {
    if let Some(rest) = address.strip_prefix('[') {
        let (host, after) = rest.split_once(']').unwrap_or((rest, ""));
        return (
            host,
            after.strip_prefix(':').and_then(|port| port.parse().ok()),
        );
    }
    match address.rsplit_once(':') {
        Some((host, port)) => (host, port.parse().ok()),
        None => (address, None),
    }
}

/// A TLS mode in libpq's words (`verify-full`) or MySQL Connector/J's (`VERIFY_IDENTITY`).
pub fn tls_mode(mode: &str) -> Option<TlsMode> {
    match mode.to_ascii_lowercase().replace('_', "-").as_str() {
        "disable" | "disabled" => Some(TlsMode::Disable),
        "allow" | "prefer" | "preferred" => Some(TlsMode::Prefer),
        "require" | "required" => Some(TlsMode::Require),
        "verify-ca" => Some(TlsMode::VerifyCa),
        "verify-full" | "verify-identity" => Some(TlsMode::VerifyFull),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_postgres_url_gives_its_host_port_database_and_parameters() {
        let url = parse("jdbc:postgresql://db.example.com:5433/shop?user=app&sslmode=verify-full")
            .unwrap();

        assert_eq!(
            url,
            JdbcUrl {
                engine: EngineKind::Postgres,
                host: "db.example.com".into(),
                port: Some(5433),
                database: Some("shop".into()),
                user: Some("app".into()),
                tls: Some(TlsMode::VerifyFull),
            }
        );
    }

    #[test]
    fn mysql_mariadb_and_sqlite_urls_are_read() {
        let mysql = parse("jdbc:mysql://localhost/").unwrap();
        assert_eq!(
            (mysql.engine, mysql.port, mysql.database),
            (EngineKind::MySql, None, None)
        );
        assert_eq!(
            parse("jdbc:mariadb://[::1]:3307,other:3306/app")
                .unwrap()
                .host,
            "::1"
        );
        assert_eq!(
            parse("jdbc:sqlite:/data/app.db")
                .unwrap()
                .database
                .as_deref(),
            Some("/data/app.db")
        );
    }

    #[test]
    fn other_engines_and_broken_urls_give_nothing() {
        assert_eq!(parse("jdbc:oracle:thin:@db:1521:orcl"), None);
        assert_eq!(parse("jdbc:postgresql:///db"), None);
        assert_eq!(parse("postgresql://db/app"), None);
    }
}
