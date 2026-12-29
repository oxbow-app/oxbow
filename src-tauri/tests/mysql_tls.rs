//! TLS modes against the compose MySQL, which serves `fixtures/tls/server.crt` (signed by
//! `fixtures/tls/ca.crt`, valid for `localhost` only). Each test asks the server for the session's cipher
//! instead of trusting that the connect succeeded. Run with:
//!
//! `cargo test --all-features --test mysql_tls -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

use std::path::{Path, PathBuf};

use oxbow_lib::domain::{Cell, ConnectionConfig, DriverError, TlsMode};
use oxbow_lib::drivers::Connector;
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};

const PASSWORD: &str = "oxbow";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/tls")
        .join(name)
}

fn config(host: &str, tls: TlsMode, ca_file: Option<&str>) -> ConnectionConfig {
    ConnectionConfig {
        id: "it-mysql-tls".into(),
        name: "Integration MySQL TLS".into(),
        engine: mysql_target::engine(),
        host: host.into(),
        port: mysql_target::port(),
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

/// Connects and returns whether the server sees the session as encrypted (a non-empty `Ssl_cipher`).
async fn encrypted(config: &ConnectionConfig) -> Result<bool, DriverError> {
    let session = mysql_target::connector()
        .connect(config, Some(PASSWORD))
        .await?;
    let sink = RecordingSink::default();
    session
        .execute("SHOW SESSION STATUS LIKE 'Ssl_cipher'", &[], &sink)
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
        [Cell::Text(name), Cell::Text(cipher)] if name == "Ssl_cipher" => Ok(!cipher.is_empty()),
        other => panic!("unexpected Ssl_cipher result: {other:?}"),
    }
}

fn assert_tls_error(result: Result<bool, DriverError>) {
    assert!(
        matches!(result, Err(DriverError::Tls { .. })),
        "expected a TLS error, got {result:?}"
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn disable_connects_without_tls() {
    let result = encrypted(&config("localhost", TlsMode::Disable, None)).await;

    assert_eq!(result, Ok(false));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn prefer_and_require_encrypt_without_checking_the_certificate() {
    for mode in [TlsMode::Prefer, TlsMode::Require] {
        // The certificate does not name 127.0.0.1 and its CA is unknown; neither mode cares.
        let result = encrypted(&config("127.0.0.1", mode, None)).await;

        assert_eq!(result, Ok(true), "{mode:?}");
    }
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn verify_full_accepts_the_right_ca_and_host() {
    let result = encrypted(&config("localhost", TlsMode::VerifyFull, Some("ca.crt"))).await;

    assert_eq!(result, Ok(true));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn verify_full_rejects_a_host_the_certificate_does_not_name() {
    assert_tls_error(encrypted(&config("127.0.0.1", TlsMode::VerifyFull, Some("ca.crt"))).await);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn verify_full_without_a_ca_file_rejects_a_certificate_the_built_in_roots_do_not_trust() {
    assert_tls_error(encrypted(&config("localhost", TlsMode::VerifyFull, None)).await);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn verify_ca_accepts_a_certificate_signed_by_the_ca() {
    let result = encrypted(&config("localhost", TlsMode::VerifyCa, Some("ca.crt"))).await;

    assert_eq!(result, Ok(true));
}

/// Known gap (see `drivers/mysql/tls.rs`): mysql_async cannot skip the host check with rustls 0.23, so
/// `VerifyCa` is as strict as `VerifyFull`. When this test fails after an upgrade, `VerifyCa` started
/// ignoring the host like libpq's `verify-ca`: flip the assertion and drop the gap from the docs.
#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn verify_ca_still_checks_the_host_name() {
    assert_tls_error(encrypted(&config("127.0.0.1", TlsMode::VerifyCa, Some("ca.crt"))).await);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn verify_modes_reject_a_certificate_from_another_ca() {
    for mode in [TlsMode::VerifyCa, TlsMode::VerifyFull] {
        assert_tls_error(encrypted(&config("localhost", mode, Some("other-ca.crt"))).await);
    }
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn cancel_works_on_a_verified_session() {
    let session = mysql_target::connector()
        .connect(
            &config("localhost", TlsMode::VerifyFull, Some("ca.crt")),
            Some(PASSWORD),
        )
        .await
        .expect("connects");
    let busy = "WITH d(n) AS (SELECT 0 UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 \
                UNION ALL SELECT 4 UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 \
                UNION ALL SELECT 8 UNION ALL SELECT 9) \
                SELECT COUNT(*) FROM d a, d b, d c, d e, d f, d g, d h, d i, d j, d k";

    let sink = RecordingSink::default();

    let (result, cancelled) = tokio::join!(session.execute(busy, &[], &sink), async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        session.cancel().await
    });

    cancelled.expect("the cancel connection verifies the server too");
    assert_eq!(result.err(), Some(DriverError::Cancelled));
}
