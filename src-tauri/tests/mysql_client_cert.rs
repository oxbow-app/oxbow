//! TLS client certificates against the compose MySQL, which trusts client certificates signed by
//! `fixtures/tls/client-ca.crt`. The user `oxbow_cert` (password `oxbow`) is created `REQUIRE X509`, so it
//! needs such a certificate on top of its password. Run with:
//!
//! `cargo test --all-features --test mysql_client_cert -- --ignored`

#![cfg(feature = "contract-tests")]

mod client_cert_support;

use client_cert_support::{CERT_USER, certificate, ensure_mysql_cert_user, fixture, value};
use oxbow_lib::domain::{
    Cell, ClientCertificate, ConnectionConfig, DriverError, EngineKind, TlsMode,
};
use oxbow_lib::drivers::Connector;
use oxbow_lib::drivers::mysql::MySqlConnector;

const PASSWORD: &str = "oxbow";

fn config(tls: TlsMode, client_certificate: Option<ClientCertificate>) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-mysql-client-cert".into(),
        name: "Integration MySQL client certificate".into(),
        engine: EngineKind::MySql,
        host: "localhost".into(),
        port: 33069,
        user: CERT_USER.into(),
        database: None,
        tls,
        ca_file: Some(fixture("ca.crt")),
        client_certificate,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    }
}

/// Connects and returns the account the server logged in, which only a certificate signed by the client CA
/// can reach.
async fn logged_in_user(config: &ConnectionConfig) -> Result<Cell, DriverError> {
    ensure_mysql_cert_user().await;
    let session = MySqlConnector::new()
        .connect(config, Some(PASSWORD))
        .await?;
    value(&*session, "SELECT SUBSTRING_INDEX(CURRENT_USER(), '@', 1)").await
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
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
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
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
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn without_a_client_certificate_the_server_refuses_the_login() {
    let result = logged_in_user(&config(TlsMode::VerifyFull, None)).await;

    assert!(
        matches!(&result, Err(DriverError::AuthenticationFailed { .. })),
        "{result:?}"
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_certificate_the_server_does_not_trust_is_rejected_clearly() {
    let untrusted = certificate("untrusted-client.crt", "untrusted-client.key");

    let result = logged_in_user(&config(TlsMode::VerifyFull, Some(untrusted))).await;

    assert!(
        matches!(&result, Err(DriverError::ClientCertificate { message }) if message.contains("server rejected")),
        "{result:?}"
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_key_of_another_certificate_fails_before_connecting() {
    let mismatched = certificate("client.crt", "client-ec.key");

    let result = logged_in_user(&config(TlsMode::Require, Some(mismatched))).await;

    assert!(
        matches!(&result, Err(DriverError::ClientCertificate { message }) if message.contains("does not belong")),
        "{result:?}"
    );
}
