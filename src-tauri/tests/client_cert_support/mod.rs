//! Shared by the client certificate tests: the fixtures, and the database users that log in by certificate.
//!
//! The users are created here instead of in the compose files, so the tests run against containers that were
//! started before they existed. Both statements tolerate a user that is already there, since tests (and test
//! binaries) run at the same time.

#![allow(dead_code, reason = "each test binary uses a different part")]

use std::path::{Path, PathBuf};

use oxbow_lib::domain::{
    Cell, ClientCertificate, ConnectionConfig, DriverError, EngineKind, TlsMode,
};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::mysql::MySqlConnector;
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};

/// The user every client certificate fixture is issued to (its CN).
pub const CERT_USER: &str = "oxbow_cert";

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/tls")
        .join(name)
}

pub fn certificate(cert: &str, key: &str) -> ClientCertificate {
    ClientCertificate {
        cert_file: fixture(cert),
        key_file: fixture(key),
    }
}

fn admin(engine: EngineKind, port: u16, user: &str) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-client-cert-admin".into(),
        name: "Integration client certificate setup".into(),
        engine,
        host: "localhost".into(),
        port,
        user: user.into(),
        database: Some("oxbow".into()),
        tls: TlsMode::Require,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    }
}

/// Creates the PostgreSQL role that `fixtures/tls/pg_hba.conf` lets in by certificate only.
pub async fn ensure_postgres_cert_user() {
    let session = PostgresConnector::new()
        .connect(&admin(EngineKind::Postgres, 54329, "oxbow"), Some("oxbow"))
        .await
        .expect("the compose PostgreSQL");
    run(
        &*session,
        "DO $$ BEGIN CREATE ROLE oxbow_cert LOGIN; \
         EXCEPTION WHEN duplicate_object OR unique_violation THEN NULL; END $$",
    )
    .await;
}

/// Creates the MySQL user that needs a certificate signed by the server's CA (`REQUIRE X509`) on top of its
/// password, `oxbow`.
pub async fn ensure_mysql_cert_user() {
    let session = MySqlConnector::new()
        .connect(&admin(EngineKind::MySql, 33069, "root"), Some("oxbow"))
        .await
        .expect("the compose MySQL");
    run(
        &*session,
        "CREATE USER IF NOT EXISTS 'oxbow_cert'@'%' IDENTIFIED BY 'oxbow' REQUIRE X509",
    )
    .await;
}

async fn run(session: &dyn Session, sql: &str) {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .expect("the setup statement runs");
}

/// The single value `sql` returns.
pub async fn value(session: &dyn Session, sql: &str) -> Result<Cell, DriverError> {
    let sink = RecordingSink::default();
    session.execute(sql, &[], &sink).await?;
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
