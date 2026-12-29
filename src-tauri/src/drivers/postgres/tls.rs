//! TLS for PostgreSQL connections: rustls with the ring provider, so no OpenSSL is linked.
//!
//! The modes follow libpq's `sslmode`, which every PostgreSQL client copies:
//! - `Disable`: plain TCP, TLS is never requested.
//! - `Prefer`: TLS without certificate verification when the server offers it, plain text otherwise. A failed
//!   handshake retries without TLS, like libpq (the retry lives in `connector.rs`).
//! - `Require`: TLS without certificate verification; a server without TLS is a `DriverError::Tls`.
//! - `VerifyCa`: TLS, and the chain must lead to the CA in `ConnectionConfig::ca_file`. The host name is not
//!   checked. libpq also refuses `verify-ca` without a root certificate.
//! - `VerifyFull`: TLS, the chain must be trusted and the certificate must name the host. With a CA file only
//!   that CA is trusted; without one, the operating system decides (on macOS, the Keychain trust settings).
//!
//! A client certificate (`ConnectionConfig::client_certificate`, libpq's `sslcert` and `sslkey`) is presented in
//! every mode that uses TLS, whenever the server asks for one; `client_certificate.rs` checks its files first.
//!
//! "Without verification" still checks the handshake signatures, so the traffic is encrypted to whoever holds
//! the certificate's key; it just does not prove who that is.

use std::path::Path;
use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{WebPkiServerVerifier, verify_server_cert_signed_by_trust_anchor};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};
use tokio_postgres::config::SslMode;
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::domain::{ConnectionConfig, DriverError, TlsMode};
use crate::drivers::client_certificate;

/// The TLS setup of one session, kept so cancel requests negotiate TLS the same way the session did.
#[derive(Clone)]
pub(super) enum Tls {
    Disabled,
    Rustls(MakeRustlsConnect),
}

impl Tls {
    pub(super) fn for_config(config: &ConnectionConfig) -> Result<Self, DriverError> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let verifier: Arc<dyn ServerCertVerifier> = match config.tls {
            TlsMode::Disable => return Ok(Self::Disabled),
            TlsMode::Prefer | TlsMode::Require => Arc::new(EncryptOnly(provider.clone())),
            TlsMode::VerifyCa => {
                let Some(ca_file) = config.ca_file.as_deref() else {
                    return Err(tls_error(
                        "verify-ca needs the server's CA certificate file",
                    ));
                };
                Arc::new(TrustedChain {
                    roots: load_roots(ca_file)?,
                    provider: provider.clone(),
                })
            }
            TlsMode::VerifyFull => full_verifier(config.ca_file.as_deref(), &provider)?,
        };
        let identity = config
            .client_certificate
            .as_ref()
            .map(|certificate| client_certificate::load(certificate, &provider))
            .transpose()?;
        let builder = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|error| tls_error(format!("could not set up TLS: {error}")))?
            .dangerous()
            .with_custom_certificate_verifier(verifier);
        let client_config = match identity {
            Some(identity) => builder
                .with_client_auth_cert(identity.chain, identity.key)
                .map_err(|error| DriverError::ClientCertificate {
                    message: error.to_string(),
                })?,
            None => builder.with_no_client_auth(),
        };
        Ok(Self::Rustls(MakeRustlsConnect::new(client_config)))
    }
}

pub(super) fn ssl_mode(mode: TlsMode) -> SslMode {
    match mode {
        TlsMode::Disable => SslMode::Disable,
        TlsMode::Prefer => SslMode::Prefer,
        TlsMode::Require | TlsMode::VerifyCa | TlsMode::VerifyFull => SslMode::Require,
    }
}

fn tls_error(message: impl Into<String>) -> DriverError {
    DriverError::Tls {
        message: message.into(),
    }
}

fn full_verifier(
    ca_file: Option<&Path>,
    provider: &Arc<CryptoProvider>,
) -> Result<Arc<dyn ServerCertVerifier>, DriverError> {
    let Some(ca_file) = ca_file else {
        let verifier = rustls_platform_verifier::Verifier::new(provider.clone())
            .map_err(|error| tls_error(format!("could not set up TLS: {error}")))?;
        return Ok(Arc::new(verifier));
    };
    let verifier = WebPkiServerVerifier::builder_with_provider(
        Arc::new(load_roots(ca_file)?),
        provider.clone(),
    )
    .build()
    .map_err(|error| tls_error(format!("could not set up TLS: {error}")))?;
    Ok(verifier)
}

/// Reads every certificate of a PEM file as a trusted root.
fn load_roots(ca_file: &Path) -> Result<RootCertStore, DriverError> {
    let unreadable = |reason: String| {
        tls_error(format!(
            "could not read the CA certificate file {}: {reason}",
            ca_file.display()
        ))
    };
    let certificates = CertificateDer::pem_file_iter(ca_file)
        .and_then(|certificates| certificates.collect::<Result<Vec<_>, _>>())
        .map_err(|error| unreadable(error.to_string()))?;
    let mut roots = RootCertStore::empty();
    let (added, _ignored) = roots.add_parsable_certificates(certificates);
    if added == 0 {
        return Err(unreadable("it holds no certificate".into()));
    }
    Ok(roots)
}

/// Accepts any certificate but still checks the handshake signatures: libpq's `prefer` and `require`.
#[derive(Debug)]
struct EncryptOnly(Arc<CryptoProvider>);

impl ServerCertVerifier for EncryptOnly {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// Checks that the chain leads to one of `roots` and is in date, without checking the host name:
/// libpq's `verify-ca`.
#[derive(Debug)]
struct TrustedChain {
    roots: RootCertStore,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for TrustedChain {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let certificate = ParsedCertificate::try_from(end_entity)?;
        verify_server_cert_signed_by_trust_anchor(
            &certificate,
            &self.roots,
            intermediates,
            now,
            self.provider.signature_verification_algorithms.all,
        )?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;

    use tokio_postgres::config::SslMode;

    use super::{Tls, ssl_mode};
    use crate::domain::{ClientCertificate, ConnectionConfig, DriverError, EngineKind, TlsMode};

    // A throwaway self-signed CA, only parsed here, never trusted by anything.
    const CA_PEM: &str = include_str!("../../../tests/fixtures/tls/ca.crt");

    fn config(tls: TlsMode, ca_file: Option<PathBuf>) -> ConnectionConfig {
        ConnectionConfig {
            id: "pg-1".into(),
            name: "Local".into(),
            engine: EngineKind::Postgres,
            host: "localhost".into(),
            port: 5432,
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

    fn tls_message(result: Result<Tls, DriverError>) -> String {
        match result {
            Err(DriverError::Tls { message }) => message,
            Err(other) => panic!("expected a TLS error, got {other:?}"),
            Ok(_) => panic!("expected a TLS error, got a connector"),
        }
    }

    #[test]
    fn maps_every_tls_mode_to_the_ssl_mode_that_negotiates_it() {
        assert_eq!(ssl_mode(TlsMode::Disable), SslMode::Disable);
        assert_eq!(ssl_mode(TlsMode::Prefer), SslMode::Prefer);
        assert_eq!(ssl_mode(TlsMode::Require), SslMode::Require);
        assert_eq!(ssl_mode(TlsMode::VerifyCa), SslMode::Require);
        assert_eq!(ssl_mode(TlsMode::VerifyFull), SslMode::Require);
    }

    #[test]
    fn disabled_tls_needs_no_connector() {
        assert!(matches!(
            Tls::for_config(&config(TlsMode::Disable, None)),
            Ok(Tls::Disabled)
        ));
    }

    #[test]
    fn unverified_and_system_verified_modes_need_no_ca_file() {
        for mode in [TlsMode::Prefer, TlsMode::Require, TlsMode::VerifyFull] {
            assert!(
                matches!(Tls::for_config(&config(mode, None)), Ok(Tls::Rustls(_))),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn verify_ca_without_a_ca_file_is_refused() {
        let message = tls_message(Tls::for_config(&config(TlsMode::VerifyCa, None)));

        assert!(message.contains("CA certificate file"), "{message}");
    }

    #[test]
    fn verify_modes_accept_a_pem_ca_file() {
        let ca = file_with(CA_PEM);
        for mode in [TlsMode::VerifyCa, TlsMode::VerifyFull] {
            let result = Tls::for_config(&config(mode, Some(ca.path().to_owned())));
            assert!(matches!(result, Ok(Tls::Rustls(_))), "{mode:?}");
        }
    }

    #[test]
    fn a_missing_ca_file_names_the_file() {
        let path = PathBuf::from("/nonexistent/oxbow-ca.pem");

        let message = tls_message(Tls::for_config(&config(TlsMode::VerifyFull, Some(path))));

        assert!(message.contains("/nonexistent/oxbow-ca.pem"), "{message}");
    }

    fn with_client_certificate(tls: TlsMode, key: &str) -> ConnectionConfig {
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls");
        ConnectionConfig {
            client_certificate: Some(ClientCertificate {
                cert_file: fixtures.join("client.crt"),
                key_file: fixtures.join(key),
            }),
            ..config(tls, None)
        }
    }

    #[test]
    fn every_tls_mode_takes_a_client_certificate() {
        for mode in [TlsMode::Prefer, TlsMode::Require, TlsMode::VerifyFull] {
            let result = Tls::for_config(&with_client_certificate(mode, "client.key"));
            assert!(matches!(result, Ok(Tls::Rustls(_))), "{mode:?}");
        }
    }

    #[test]
    fn a_wrong_client_key_fails_before_connecting_in_every_tls_mode() {
        for mode in [TlsMode::Prefer, TlsMode::Require, TlsMode::VerifyFull] {
            let result = Tls::for_config(&with_client_certificate(mode, "client-ec.key"));
            assert!(
                matches!(result, Err(DriverError::ClientCertificate { .. })),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn disabled_tls_ignores_the_client_certificate() {
        let result = Tls::for_config(&with_client_certificate(TlsMode::Disable, "client-ec.key"));

        assert!(matches!(result, Ok(Tls::Disabled)));
    }

    #[test]
    fn a_file_without_certificates_is_refused() {
        let empty = file_with("not a certificate\n");

        let message = tls_message(Tls::for_config(&config(
            TlsMode::VerifyCa,
            Some(empty.path().to_owned()),
        )));

        assert!(message.contains("no certificate"), "{message}");
    }
}
