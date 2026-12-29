use serde::Serialize;

use crate::connections::import::locations::SourceLocations;
use crate::connections::import::{
    FoundConnection, SourceReport, SourceScan, datagrip, dbeaver, my_cnf, pgpass, tableplus,
};
use crate::domain::{ConnectionConfig, EngineKind};

/// What every source gave, for the Import Connections sheet. The secrets stay in [`FoundConnection`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub sources: Vec<SourceReport>,
    pub connections: Vec<FoundConnection>,
}

/// Looks in every source and marks the connections Oxbow already has (`existing`).
pub fn scan_all(locations: &SourceLocations, existing: &[ConnectionConfig]) -> ScanReport {
    let scans = [
        tableplus::scan(&locations.tableplus_connections()),
        dbeaver::scan(&locations.dbeaver_workspaces()),
        datagrip::scan(locations),
        pgpass::scan(&locations.pgpass()),
        my_cnf::scan(&locations.my_cnf(), locations.login_name.as_deref()),
    ];
    let mut report = ScanReport::default();
    for SourceScan {
        report: source,
        found,
    } in scans
    {
        report.sources.push(source);
        report
            .connections
            .extend(found.into_iter().map(|found| FoundConnection {
                duplicate_of: duplicate_of(&found.config, existing),
                ..found
            }));
    }
    report
}

/// The name of a saved connection to the same database, as the same user: same file for SQLite; else same
/// engine family (MySQL and MariaDB are one), host (ignoring case), port, user and database.
fn duplicate_of(found: &ConnectionConfig, existing: &[ConnectionConfig]) -> Option<String> {
    existing
        .iter()
        .find(|saved| same_target(found, saved))
        .map(|saved| saved.name.clone())
}

fn same_target(a: &ConnectionConfig, b: &ConnectionConfig) -> bool {
    if family(a.engine) != family(b.engine) {
        return false;
    }
    if a.engine == EngineKind::Sqlite {
        return a.database == b.database;
    }
    a.host.eq_ignore_ascii_case(&b.host)
        && a.port == b.port
        && a.user == b.user
        && a.database.as_deref().unwrap_or_default() == b.database.as_deref().unwrap_or_default()
}

fn family(engine: EngineKind) -> EngineKind {
    match engine {
        EngineKind::MariaDb => EngineKind::MySql,
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::import::ImportSource;

    fn locations(dir: &std::path::Path) -> SourceLocations {
        SourceLocations {
            home: dir.join("home"),
            data_dir: dir.join("data"),
            config_dir: dir.join("config"),
            pgpass_file: Some(dir.join("pgpass")),
            login_name: None,
        }
    }

    #[test]
    fn every_source_is_reported_and_known_connections_are_marked() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("pgpass"),
            "db:5432:shop:app:pw\nother:5432:*:app:pw\n",
        )
        .unwrap();
        let mut saved = FoundConnection::new(
            ImportSource::PgPass,
            String::new(),
            "Shop".into(),
            EngineKind::Postgres,
        )
        .config;
        saved.host = "DB".into();
        saved.user = "app".into();
        saved.database = Some("shop".into());

        let report = scan_all(&locations(dir.path()), &[saved]);

        assert_eq!(report.sources.len(), ImportSource::ALL.len());
        assert_eq!(
            report
                .sources
                .iter()
                .filter(|source| source.present)
                .count(),
            1
        );
        assert_eq!(report.connections[0].duplicate_of.as_deref(), Some("Shop"));
        assert_eq!(report.connections[1].duplicate_of, None);
    }

    #[test]
    fn secrets_are_not_sent_to_the_window() {
        let found = FoundConnection::new(
            ImportSource::PgPass,
            "k".into(),
            "N".into(),
            EngineKind::Postgres,
        )
        .with_password(Some("s3cret".into()));

        let json = serde_json::to_string(&found).unwrap();

        assert!(!json.contains("s3cret"));
    }
}
