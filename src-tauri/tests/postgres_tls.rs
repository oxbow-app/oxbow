//! TLS modes against the compose PostgreSQL, which serves `fixtures/tls/server.crt` (signed by
//! `fixtures/tls/ca.crt`, valid for `localhost` only). Each test asks the server whether the session is
//! encrypted instead of trusting that the connect succeeded. Run with:
//!
//! `cargo test --all-features --test postgres_tls -- --ignored`

#![cfg(feature = "contract-tests")]

use std::path::{Path, PathBuf};

use oxbow_lib::domain::{Cell, ConnectionConfig, DriverError, EngineKind, TlsMode};
use oxbow_lib::drivers::Connector;
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::postgres::PostgresConnector;

const PASSWORD: &str = "oxbow";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/tls")
        .join(name)
}

fn config(host: &str, tls: TlsMode, ca_file: Option<&str>) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-postgres-tls".into(),
        name: "Integration PostgreSQL TLS".into(),
        engine: EngineKind::Postgres,
        host: host.into(),
        port: 54329,
        user: "oxbow".into(),
        database: Some("oxbow".into()),
        tls,
        ca_file: ca_file.map(fixture),
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    }
}

/// Connects and returns whether the server sees the session as encrypted.
async fn encrypted(config: &ConnectionConfig) -> Result<bool, DriverError> {
    let session = PostgresConnector::new()
        .connect(config, Some(PASSWORD))
        .await?;
    let sink = RecordingSink::default();
    session
        .execute(
            "select ssl from pg_stat_ssl where pid = pg_backend_pid()",
            &[],
            &sink,
        )
        .await?;
    let cells: Vec<Cell> = sink
        .events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows.into_iter().flatten().collect(),
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect();
    match cells.as_slice() {
        [Cell::Bool(ssl)] => Ok(*ssl),
        other => panic!("unexpected pg_stat_ssl result: {other:?}"),
    }
}

fn assert_tls_error(result: Result<bool, DriverError>) {
    assert!(
        matches!(result, Err(DriverError::Tls { .. })),
        "expected a TLS error, got {result:?}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn disable_connects_without_tls() {
    let result = encrypted(&config("localhost", TlsMode::Disable, None)).await;

    assert_eq!(result, Ok(false));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn prefer_and_require_encrypt_without_checking_the_certificate() {
    for mode in [TlsMode::Prefer, TlsMode::Require] {
        let result = encrypted(&config("127.0.0.1", mode, None)).await;

        assert_eq!(result, Ok(true), "{mode:?}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn verify_full_accepts_the_right_ca_and_host() {
    let result = encrypted(&config("localhost", TlsMode::VerifyFull, Some("ca.crt"))).await;

    assert_eq!(result, Ok(true));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn verify_full_rejects_a_host_the_certificate_does_not_name() {
    assert_tls_error(encrypted(&config("127.0.0.1", TlsMode::VerifyFull, Some("ca.crt"))).await);
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn verify_full_without_a_ca_file_rejects_a_certificate_the_system_does_not_trust() {
    assert_tls_error(encrypted(&config("localhost", TlsMode::VerifyFull, None)).await);
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn verify_ca_ignores_the_host_name() {
    let result = encrypted(&config("127.0.0.1", TlsMode::VerifyCa, Some("ca.crt"))).await;

    assert_eq!(result, Ok(true));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn verify_modes_reject_a_certificate_from_another_ca() {
    for mode in [TlsMode::VerifyCa, TlsMode::VerifyFull] {
        assert_tls_error(encrypted(&config("localhost", mode, Some("other-ca.crt"))).await);
    }
}
