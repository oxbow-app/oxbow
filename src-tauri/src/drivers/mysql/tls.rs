//! TLS for MySQL connections: mysql_async's rustls support with the ring provider, so no OpenSSL is linked.
//!
//! The modes follow libpq's `sslmode`, which MySQL's own `--ssl-mode` copies (`DISABLED`, `PREFERRED`,
//! `REQUIRED`, `VERIFY_CA`, `VERIFY_IDENTITY`):
//! - `Disable`: plain TCP, TLS is never requested.
//! - `Prefer`: TLS without certificate verification when the server offers it, plain text otherwise. A server
//!   without TLS or a failed handshake retries without TLS (the retry lives in `connector.rs`).
//! - `Require`: TLS without certificate verification; a server without TLS is a `DriverError::Tls`.
//! - `VerifyCa`: TLS, and the chain must lead to the CA in `ConnectionConfig::ca_file`; refused without one.
//! - `VerifyFull`: TLS, the chain must be trusted and the certificate must name the host. With a CA file only
//!   that CA is trusted; without one, the Mozilla roots built into mysql_async (`webpki-roots`).
//!
//! A client certificate (`ConnectionConfig::client_certificate`, MySQL's `--ssl-cert` and `--ssl-key`) is
//! presented in every mode that uses TLS; `client_certificate.rs` checks its files first.
//!
//! "Without verification" still checks the handshake signatures, so the traffic is encrypted to whoever holds
//! the certificate's key; it just does not prove who that is.
//!
//! Gaps, because mysql_async builds the rustls configuration itself and takes no custom verifier:
//! - `VerifyCa` also checks the host name. mysql_async's `danger_skip_domain_validation` looks for the text
//!   `NotValidForName` in the rustls error, but rustls 0.23 reports a name mismatch as "certificate not valid
//!   for name …", so the mismatch is never skipped. The mode is therefore stricter than libpq's `verify-ca`,
//!   never weaker; `tests/mysql_tls.rs` pins this down so an upgrade that fixes it is noticed.
//! - `VerifyFull` without a CA file trusts the Mozilla root list, not the macOS Keychain (PostgreSQL uses the
//!   Keychain through `rustls-platform-verifier`). A company CA installed only in the Keychain needs its PEM
//!   file in `ca_file`.

use std::path::Path;

use mysql_async::{ClientIdentity, SslOpts};
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;

use crate::domain::{ConnectionConfig, DriverError, TlsMode};
use crate::drivers::client_certificate;

/// The TLS options for `config`, or `None` for plain TCP.
pub(super) fn ssl_opts(config: &ConnectionConfig) -> Result<Option<SslOpts>, DriverError> {
    let ca_file = config.ca_file.as_deref();
    let server_opts = match config.tls {
        TlsMode::Disable => return Ok(None),
        TlsMode::Prefer | TlsMode::Require => {
            SslOpts::default().with_danger_accept_invalid_certs(true)
        }
        TlsMode::VerifyCa => {
            let Some(ca_file) = ca_file else {
                return Err(tls_error(
                    "verify-ca needs the server's CA certificate file",
                ));
            };
            trusting_only(ca_file)?.with_danger_skip_domain_validation(true)
        }
        TlsMode::VerifyFull => match ca_file {
            Some(ca_file) => trusting_only(ca_file)?,
            None => SslOpts::default(),
        },
    };
    Ok(Some(
        server_opts.with_client_identity(client_identity(config)?),
    ))
}

/// The client certificate to present, checked here (see `drivers/client_certificate.rs`) and handed to
/// mysql_async as the files' contents, so it does not read the files a second time.
fn client_identity(config: &ConnectionConfig) -> Result<Option<ClientIdentity>, DriverError> {
    let Some(certificate) = config.client_certificate.as_ref() else {
        return Ok(None);
    };
    let identity =
        client_certificate::load(certificate, &rustls::crypto::ring::default_provider())?;
    Ok(Some(ClientIdentity::new(
        identity.chain_pem.into(),
        identity.key_pem.into(),
    )))
}

/// Options that trust only the CA certificates in `ca_file`.
fn trusting_only(ca_file: &Path) -> Result<SslOpts, DriverError> {
    Ok(SslOpts::default()
        .with_root_certs(vec![load_ca_pem(ca_file)?.into()])
        .with_disable_built_in_roots(true))
}

/// Reads the PEM file and checks it holds at least one certificate, so a wrong path or file is a clear TLS
/// error here instead of an I/O error from inside the connect (which would read as "unreachable").
fn load_ca_pem(ca_file: &Path) -> Result<Vec<u8>, DriverError> {
    let unreadable = |reason: String| {
        tls_error(format!(
            "could not read the CA certificate file {}: {reason}",
            ca_file.display()
        ))
    };
    let pem = std::fs::read(ca_file).map_err(|error| unreadable(error.to_string()))?;
    let certificates = CertificateDer::pem_slice_iter(&pem)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| unreadable(error.to_string()))?;
    if certificates.is_empty() {
        return Err(unreadable("it holds no certificate".into()));
    }
    Ok(pem)
}

fn tls_error(message: impl Into<String>) -> DriverError {
    DriverError::Tls {
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;

    use mysql_async::SslOpts;

    use super::ssl_opts;
    use crate::domain::{ClientCertificate, ConnectionConfig, DriverError, EngineKind, TlsMode};

    // A throwaway self-signed CA, only parsed here, never trusted by anything.
    const CA_PEM: &str = include_str!("../../../tests/fixtures/tls/ca.crt");

    fn config(tls: TlsMode, ca_file: Option<PathBuf>) -> ConnectionConfig {
        ConnectionConfig {
            id: "my-1".into(),
            name: "Local".into(),
            engine: EngineKind::MySql,
            host: "localhost".into(),
            port: 3306,
            user: "oxbow".into(),
            database: None,
            tls,
            ca_file,
            client_certificate: None,
            secret_ref: None,
            ssh: None,
            query_timeout_seconds: None,
            read_only: false,
        }
    }

    fn file_with(contents: &str) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().expect("a temp file");
        file.write_all(contents.as_bytes()).expect("written");
        file
    }

    fn opts(tls: TlsMode, ca_file: Option<PathBuf>) -> SslOpts {
        ssl_opts(&config(tls, ca_file))
            .expect("valid options")
            .expect("TLS is on")
    }

    fn tls_message(tls: TlsMode, ca_file: Option<PathBuf>) -> String {
        match ssl_opts(&config(tls, ca_file)) {
            Err(DriverError::Tls { message }) => message,
            other => panic!("expected a TLS error, got {other:?}"),
        }
    }

    #[test]
    fn disable_requests_no_tls() {
        assert_eq!(ssl_opts(&config(TlsMode::Disable, None)), Ok(None));
    }

    #[test]
    fn prefer_and_require_accept_any_certificate() {
        for mode in [TlsMode::Prefer, TlsMode::Require] {
            let opts = opts(mode, None);
            assert!(opts.accept_invalid_certs(), "{mode:?}");
            assert!(opts.root_certs().is_empty(), "{mode:?}");
        }
    }

    #[test]
    fn verify_ca_trusts_only_the_ca_file_and_asks_to_skip_the_host() {
        let ca = file_with(CA_PEM);

        let opts = opts(TlsMode::VerifyCa, Some(ca.path().to_owned()));

        assert!(!opts.accept_invalid_certs());
        assert!(opts.skip_domain_validation());
        assert!(opts.disable_built_in_roots());
        assert_eq!(opts.root_certs().len(), 1);
    }

    #[test]
    fn verify_ca_without_a_ca_file_is_refused() {
        assert!(tls_message(TlsMode::VerifyCa, None).contains("CA certificate file"));
    }

    #[test]
    fn verify_full_with_a_ca_file_trusts_only_that_ca_and_checks_the_host() {
        let ca = file_with(CA_PEM);

        let opts = opts(TlsMode::VerifyFull, Some(ca.path().to_owned()));

        assert!(!opts.accept_invalid_certs());
        assert!(!opts.skip_domain_validation());
        assert!(opts.disable_built_in_roots());
        assert_eq!(opts.root_certs().len(), 1);
    }

    #[test]
    fn verify_full_without_a_ca_file_uses_the_built_in_roots() {
        let opts = opts(TlsMode::VerifyFull, None);

        assert!(!opts.accept_invalid_certs());
        assert!(!opts.skip_domain_validation());
        assert!(!opts.disable_built_in_roots());
        assert!(opts.root_certs().is_empty());
    }

    #[test]
    fn a_missing_ca_file_names_the_file() {
        let path = PathBuf::from("/nonexistent/oxbow-ca.pem");

        assert!(tls_message(TlsMode::VerifyFull, Some(path)).contains("/nonexistent/oxbow-ca.pem"));
    }

    fn with_client_certificate(tls: TlsMode, key: &str) -> ConnectionConfig {
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls");
        ConnectionConfig {
            client_certificate: Some(ClientCertificate {
                cert_file: fixtures.join("client.crt"),
                key_file: fixtures.join(key),
            }),
            ca_file: Some(fixtures.join("ca.crt")),
            ..config(tls, None)
        }
    }

    #[test]
    fn every_tls_mode_presents_the_client_certificate() {
        for mode in [
            TlsMode::Prefer,
            TlsMode::Require,
            TlsMode::VerifyCa,
            TlsMode::VerifyFull,
        ] {
            let opts = ssl_opts(&with_client_certificate(mode, "client.key"))
                .expect("valid options")
                .expect("TLS is on");
            assert!(opts.client_identity().is_some(), "{mode:?}");
        }
    }

    #[test]
    fn without_a_client_certificate_none_is_presented() {
        assert!(opts(TlsMode::Require, None).client_identity().is_none());
    }

    #[test]
    fn a_wrong_client_key_fails_before_connecting() {
        let result = ssl_opts(&with_client_certificate(TlsMode::Require, "client-ec.key"));

        assert!(
            matches!(result, Err(DriverError::ClientCertificate { .. })),
            "{result:?}"
        );
    }

    #[test]
    fn disabled_tls_ignores_the_client_certificate() {
        let config = with_client_certificate(TlsMode::Disable, "client-ec.key");

        assert_eq!(ssl_opts(&config), Ok(None));
    }

    #[test]
    fn a_file_without_certificates_is_refused() {
        let empty = file_with("not a certificate\n");

        assert!(
            tls_message(TlsMode::VerifyCa, Some(empty.path().to_owned()))
                .contains("no certificate")
        );
    }
}
