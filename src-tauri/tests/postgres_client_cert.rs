//! TLS client certificates against the compose PostgreSQL, which trusts client certificates signed by
//! `fixtures/tls/client-ca.crt` and lets the role `oxbow_cert` in by certificate only (`fixtures/tls/pg_hba.conf`,
//! `hostssl … cert`). Run with:
//!
//! `cargo test --all-features --test postgres_client_cert -- --ignored`

#![cfg(feature = "contract-tests")]

mod client_cert_support;

use client_cert_support::{CERT_USER, certificate, ensure_postgres_cert_user, fixture, value};
use oxbow_lib::domain::{
    Cell, ClientCertificate, ConnectionConfig, DriverError, EngineKind, TlsMode,
};
use oxbow_lib::drivers::Connector;
use oxbow_lib::drivers::postgres::PostgresConnector;

fn config(tls: TlsMode, client_certificate: Option<ClientCertificate>) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-postgres-client-cert".into(),
        name: "Integration PostgreSQL client certificate".into(),
        engine: EngineKind::Postgres,
        host: "localhost".into(),
        port: 54329,
        user: CERT_USER.into(),
        database: Some("oxbow".into()),
        tls,
        ca_file: Some(fixture("ca.crt")),
        client_certificate,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    }
}

/// Connects without a password and returns the user the server logged in.
async fn logged_in_user(config: &ConnectionConfig) -> Result<Cell, DriverError> {
    ensure_postgres_cert_user().await;
    let session = PostgresConnector::new().connect(config, None).await?;
    value(&*session, "select current_user::text").await
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_client_certificate_logs_in_in_every_tls_mode() {
    for mode in [
        TlsMode::Prefer,
        TlsMode::Require,
        TlsMode::VerifyCa,
        TlsMode::VerifyFull,
    ] {
        let result =
            logged_in_user(&config(mode, Some(certificate("client.crt", "client.key")))).await;

        assert_eq!(result, Ok(Cell::Text(CERT_USER.into())), "{mode:?}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn pkcs1_and_sec1_keys_log_in() {
    for (cert, key) in [
        ("client.crt", "client-pkcs1.key"),
        ("client-ec.crt", "client-ec.key"),
    ] {
        let result =
            logged_in_user(&config(TlsMode::VerifyFull, Some(certificate(cert, key)))).await;

        assert_eq!(result, Ok(Cell::Text(CERT_USER.into())), "{key}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn without_a_client_certificate_the_server_asks_for_one() {
    let result = logged_in_user(&config(TlsMode::VerifyFull, None)).await;

    assert!(
        matches!(&result, Err(DriverError::ClientCertificate { message }) if message.contains("certificate")),
        "{result:?}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_certificate_the_server_does_not_trust_is_rejected_clearly() {
    let untrusted = certificate("untrusted-client.crt", "untrusted-client.key");

    let result = logged_in_user(&config(TlsMode::VerifyFull, Some(untrusted))).await;

    assert!(
        matches!(&result, Err(DriverError::ClientCertificate { message }) if message.contains("server rejected")),
        "{result:?}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_key_of_another_certificate_fails_before_connecting() {
    let mismatched = certificate("client.crt", "client-ec.key");

    let result = logged_in_user(&config(TlsMode::Require, Some(mismatched))).await;

    assert!(
        matches!(&result, Err(DriverError::ClientCertificate { message }) if message.contains("does not belong")),
        "{result:?}"
    );
}
