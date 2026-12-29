//! DataGrip (and the other JetBrains IDEs with its database tools): each project keeps its data sources in
//! `.idea/dataSources.xml` (the shared part: name, driver, URL) and `.idea/dataSources.local.xml` (the user's
//! part: user name, SSH and TLS). Global data sources live the same way in the IDE's `options` folder, and
//! SSH servers in `options/sshConfigs.xml`. Passwords are in the system keychain or KeePass, which Oxbow does
//! not read, so these connections come without them.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::connections::import::jdbc_url::{self, JdbcUrl};
use crate::connections::import::locations::{SourceLocations, file_name, subfolders};
use crate::connections::import::xml_records::{XmlRecord, records};
use crate::connections::import::{
    FoundConnection, ImportSource, PasswordState, SourceNote, SourceReport, SourceScan,
};
use crate::domain::{ClientCertificate, EngineKind, SshAuth, SshTunnelConfig};

const SOURCE: ImportSource = ImportSource::DataGrip;
const SHARED_FILE: &str = "dataSources.xml";
const LOCAL_FILE: &str = "dataSources.local.xml";

/// The data sources of every DataGrip version's global options and projects, and of the projects in
/// `~/DataGripProjects`. The newest version comes first, and a data source seen twice (a project opened by
/// two versions) is listed once.
pub fn scan(locations: &SourceLocations) -> SourceScan {
    let versions = datagrip_versions(&locations.jetbrains());
    let mut folders: Vec<(PathBuf, PathBuf)> = Vec::new();
    for version in &versions {
        let options = version.join("options");
        folders.push((options.clone(), options.clone()));
        for project in subfolders(&version.join("projects")) {
            folders.push((project.join(".idea"), options.clone()));
        }
    }
    let fallback_options = versions.first().map(|version| version.join("options"));
    for project in subfolders(&locations.datagrip_projects()) {
        let options = fallback_options.clone().unwrap_or_default();
        folders.push((project.join(".idea"), options));
    }
    let folders: Vec<_> = folders
        .into_iter()
        .filter(|(folder, _)| folder.join(SHARED_FILE).is_file())
        .collect();
    if versions.is_empty() && folders.is_empty() {
        return SourceScan::absent(SOURCE);
    }
    let mut scan = SourceScan {
        report: SourceReport::present(SOURCE),
        found: Vec::new(),
    };
    let mut seen = HashSet::new();
    let mut unsupported = 0;
    for (folder, options) in &folders {
        unsupported += scan_folder(folder, options, &mut seen, &mut scan);
    }
    if unsupported > 0 {
        scan.report
            .note(SourceNote::UnsupportedEngines { count: unsupported });
    }
    if scan
        .found
        .iter()
        .any(|found| found.password == PasswordState::Unreadable)
    {
        scan.report.note(SourceNote::PasswordsUnreadable);
    }
    scan
}

/// `DataGrip<version>` folders, newest first.
fn datagrip_versions(jetbrains: &Path) -> Vec<PathBuf> {
    let mut versions: Vec<PathBuf> = subfolders(jetbrains)
        .into_iter()
        .filter(|folder| file_name(folder).starts_with("DataGrip"))
        .collect();
    versions.sort_by_key(|folder| std::cmp::Reverse(version_key(&file_name(folder))));
    versions
}

/// `DataGrip2025.2` → `[2025, 2]`, so 2025.10 sorts after 2025.9.
fn version_key(name: &str) -> Vec<u32> {
    name.trim_start_matches("DataGrip")
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

/// Adds the data sources of one `.idea` or `options` folder; returns how many were for other engines.
fn scan_folder(
    folder: &Path,
    options: &Path,
    seen: &mut HashSet<String>,
    scan: &mut SourceScan,
) -> usize {
    let shared_path = folder.join(SHARED_FILE);
    let Some(shared) = read_records(&shared_path) else {
        scan.report.note(SourceNote::Unreadable {
            file: file_name(&shared_path),
        });
        return 0;
    };
    let local = read_records(&folder.join(LOCAL_FILE)).unwrap_or_default();
    let local_by_id: HashMap<&str, &XmlRecord> = local
        .iter()
        .filter_map(|record| Some((record.attribute("uuid")?, record)))
        .collect();
    let ssh_configs = ssh_configs(options);
    let mut unsupported = 0;
    for record in &shared {
        let id = record.attribute("uuid").unwrap_or_default().to_owned();
        if !id.is_empty() && !seen.insert(id.clone()) {
            continue;
        }
        let local = local_by_id.get(id.as_str()).copied();
        match to_found(record, local, &ssh_configs) {
            Some(found) => scan.found.push(FoundConnection {
                key: format!("datagrip:{}:{id}", folder.display()),
                ..found
            }),
            None => unsupported += 1,
        }
    }
    unsupported
}

fn read_records(path: &Path) -> Option<Vec<XmlRecord>> {
    let text = std::fs::read_to_string(path).ok()?;
    records(&text, "data-source")
}

/// The SSH servers DataGrip knows, by id.
fn ssh_configs(options: &Path) -> HashMap<String, XmlRecord> {
    let Ok(text) = std::fs::read_to_string(options.join("sshConfigs.xml")) else {
        return HashMap::new();
    };
    records(&text, "sshConfig")
        .unwrap_or_default()
        .into_iter()
        .filter_map(|record| Some((record.attribute("id")?.to_owned(), record)))
        .collect()
}

fn to_found(
    shared: &XmlRecord,
    local: Option<&XmlRecord>,
    ssh_configs: &HashMap<String, XmlRecord>,
) -> Option<FoundConnection> {
    let url = shared.field("jdbc-url").and_then(jdbc_url::parse);
    let engine = url
        .as_ref()
        .map(|url| url.engine)
        .or_else(|| engine_of(shared))?;
    let name = shared.attribute("name").unwrap_or("Data source").to_owned();
    let mut found = FoundConnection::new(SOURCE, String::new(), name, engine);
    fill_address(&mut found, url.as_ref());
    found.config.read_only = [Some(shared), local]
        .into_iter()
        .flatten()
        .any(|record| record.attribute("read-only") == Some("true"));
    let Some(local) = local else {
        return Some(found);
    };
    if let Some(user) = local.field("user-name") {
        found.config.user = user.to_owned();
    }
    if engine != EngineKind::Sqlite && local.field("secret-storage") != Some("forget") {
        found.password = PasswordState::Unreadable;
    }
    apply_tls(&mut found, local);
    apply_ssh(&mut found, local, ssh_configs);
    Some(found)
}

/// The engine from `driver-ref` when the URL says nothing Oxbow reads.
fn engine_of(shared: &XmlRecord) -> Option<EngineKind> {
    let driver = shared.field("driver-ref")?.to_ascii_lowercase();
    if driver.starts_with("postgres") {
        return Some(EngineKind::Postgres);
    }
    if driver.starts_with("mariadb") {
        return Some(EngineKind::MariaDb);
    }
    if driver.starts_with("mysql") {
        return Some(EngineKind::MySql);
    }
    driver.starts_with("sqlite").then_some(EngineKind::Sqlite)
}

fn fill_address(found: &mut FoundConnection, url: Option<&JdbcUrl>) {
    let Some(url) = url else {
        return;
    };
    found.config.host = url.host.clone();
    if let Some(port) = url.port {
        found.config.port = port;
    }
    found.config.database = url.database.clone();
    if let Some(user) = &url.user {
        found.config.user = user.clone();
    }
    if let Some(tls) = url.tls {
        found.config.tls = tls;
    }
}

fn apply_tls(found: &mut FoundConnection, local: &XmlRecord) {
    if local.field("ssl-config/enabled") != Some("true") {
        return;
    }
    found.config.tls = local
        .field("ssl-config/mode")
        .and_then(jdbc_url::tls_mode)
        .unwrap_or(crate::domain::TlsMode::Require);
    found.config.ca_file = local.field("ssl-config/ca-cert").map(Into::into);
    let cert = local.field("ssl-config/client-cert");
    let key = local.field("ssl-config/client-key");
    if let (Some(cert), Some(key)) = (cert, key) {
        found.config.client_certificate = Some(ClientCertificate {
            cert_file: cert.into(),
            key_file: key.into(),
        });
    }
}

/// The SSH server of `ssh-config-id` in `sshConfigs.xml`. `OPEN_SSH` means "as `~/.ssh/config` and the agent
/// say", which is ssh-agent here.
fn apply_ssh(
    found: &mut FoundConnection,
    local: &XmlRecord,
    ssh_configs: &HashMap<String, XmlRecord>,
) {
    if local.field("ssh-properties/enabled") != Some("true") {
        return;
    }
    let Some(config) = local
        .field("ssh-properties/ssh-config-id")
        .and_then(|id| ssh_configs.get(id))
    else {
        return;
    };
    let Some(host) = config.attribute("host") else {
        return;
    };
    let auth = match config.attribute("authType") {
        Some("KEY_PAIR") => SshAuth::PrivateKey {
            key_file: config.attribute("keyPath").unwrap_or_default().into(),
        },
        Some("OPEN_SSH") => SshAuth::Agent,
        _ => SshAuth::Password,
    };
    found.config.ssh = Some(SshTunnelConfig {
        host: host.to_owned(),
        port: config
            .attribute("port")
            .and_then(|port| port.parse().ok())
            .unwrap_or(22),
        user: config.attribute("username").unwrap_or_default().to_owned(),
        auth,
        secret_ref: None,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::TlsMode;

    const SHARED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<project version="4">
  <component name="DataSourceManagerImpl" format="xml" multifile-model="true">
    <data-source source="LOCAL" name="shop@db" uuid="u1">
      <driver-ref>postgresql</driver-ref>
      <jdbc-driver>org.postgresql.Driver</jdbc-driver>
      <jdbc-url>jdbc:postgresql://db.example.com:5433/shop</jdbc-url>
    </data-source>
    <data-source source="LOCAL" name="local mysql" uuid="u2" read-only="true">
      <driver-ref>mysql.8</driver-ref>
      <jdbc-url>jdbc:mysql://localhost:3306</jdbc-url>
    </data-source>
    <data-source source="LOCAL" name="warehouse" uuid="u3">
      <driver-ref>snowflake</driver-ref>
      <jdbc-url>jdbc:snowflake://acme.snowflakecomputing.com</jdbc-url>
    </data-source>
  </component>
</project>"#;

    const LOCAL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<project version="4">
  <component name="dataSourceStorageLocal" created-in="DB-252">
    <data-source name="shop@db" uuid="u1">
      <secret-storage>master_key</secret-storage>
      <user-name>app</user-name>
      <ssh-properties><enabled>true</enabled><ssh-config-id>s1</ssh-config-id></ssh-properties>
      <ssl-config><ca-cert>/certs/ca.pem</ca-cert><enabled>true</enabled><mode>VERIFY_CA</mode></ssl-config>
    </data-source>
  </component>
</project>"#;

    const SSH: &str = r#"<application><component name="SshConfigs"><configs>
      <sshConfig authType="KEY_PAIR" host="bastion.example.com" id="s1" keyPath="/keys/id_ed25519" port="2222" username="deploy" />
    </configs></component></application>"#;

    fn locations(dir: &Path) -> SourceLocations {
        SourceLocations {
            home: dir.join("home"),
            data_dir: dir.join("data"),
            config_dir: dir.join("config"),
            pgpass_file: None,
            login_name: None,
        }
    }

    fn write(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn project_data_sources_come_with_their_user_ssh_and_tls_without_passwords() {
        let dir = tempfile::tempdir().unwrap();
        let locations = locations(dir.path());
        let version = locations.jetbrains().join("DataGrip2025.2");
        let idea = version.join("projects").join("shop").join(".idea");
        write(idea.join(SHARED_FILE), SHARED);
        write(idea.join(LOCAL_FILE), LOCAL);
        write(version.join("options").join("sshConfigs.xml"), SSH);

        let scan = scan(&locations);

        let [shop, mysql] = scan.found.as_slice() else {
            panic!("two connections: {:?}", scan.found);
        };
        assert_eq!(shop.config.name, "shop@db");
        assert_eq!(shop.config.user, "app");
        assert_eq!(shop.config.port, 5433);
        assert_eq!(shop.config.tls, TlsMode::VerifyCa);
        assert_eq!(shop.password, PasswordState::Unreadable);
        let ssh = shop.config.ssh.as_ref().unwrap();
        assert_eq!(ssh.user, "deploy");
        assert_eq!(
            ssh.auth,
            SshAuth::PrivateKey {
                key_file: "/keys/id_ed25519".into()
            }
        );
        assert_eq!(mysql.config.engine, EngineKind::MySql);
        assert!(mysql.config.read_only);
        assert_eq!(mysql.password, PasswordState::None);
        assert!(scan.report.notes.contains(&SourceNote::PasswordsUnreadable));
        assert!(
            scan.report
                .notes
                .contains(&SourceNote::UnsupportedEngines { count: 1 })
        );
    }

    #[test]
    fn a_project_two_versions_opened_is_listed_once_from_the_newest() {
        let dir = tempfile::tempdir().unwrap();
        let locations = locations(dir.path());
        for version in ["DataGrip2024.3", "DataGrip2025.10", "DataGrip2025.9"] {
            let idea = locations
                .jetbrains()
                .join(version)
                .join("projects")
                .join("shop")
                .join(".idea");
            write(idea.join(SHARED_FILE), &SHARED.replace("shop@db", version));
        }

        let scan = scan(&locations);

        assert_eq!(scan.found.len(), 2);
        assert_eq!(scan.found[0].config.name, "DataGrip2025.10");
    }

    #[test]
    fn projects_in_the_default_folder_are_read_too() {
        let dir = tempfile::tempdir().unwrap();
        let locations = locations(dir.path());
        let idea = locations.datagrip_projects().join("shop").join(".idea");
        write(idea.join(SHARED_FILE), SHARED);

        assert_eq!(scan(&locations).found.len(), 2);
    }

    #[test]
    fn nothing_installed_is_an_absent_source() {
        let dir = tempfile::tempdir().unwrap();

        assert!(!scan(&locations(dir.path())).report.present);
    }
}
