//! Loads a TLS client certificate and its key for the drivers that speak TLS through rustls.
//!
//! Every check happens here, before connecting, so a wrong file is a `DriverError::ClientCertificate` that names
//! it, instead of an I/O or handshake error from inside the driver (which would read as "unreachable"):
//! - the certificate file must hold at least one PEM certificate; the first is the client's, the rest its chain;
//! - the key file must hold an unencrypted PEM key: PKCS#8 (`PRIVATE KEY`), PKCS#1 (`RSA PRIVATE KEY`) or SEC1
//!   (`EC PRIVATE KEY`). An encrypted key would need a passphrase Oxbow does not ask for, so it is refused with
//!   a message that says so;
//! - the key must belong to the certificate.

use std::path::Path;

use rustls::crypto::CryptoProvider;
use rustls::pki_types::pem::{self, PemObject};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::sign::CertifiedKey;
use rustls::{Error as RustlsError, InconsistentKeys};

use crate::domain::{ClientCertificate, DriverError};

/// PEM labels and headers that mark an encrypted key: PKCS#8 `ENCRYPTED PRIVATE KEY`, and the legacy OpenSSL
/// form of PKCS#1 and SEC1 (`Proc-Type: 4,ENCRYPTED` inside an `RSA` or `EC PRIVATE KEY` block).
const ENCRYPTED_MARKERS: [&str; 2] = [
    "-----BEGIN ENCRYPTED PRIVATE KEY-----",
    "Proc-Type: 4,ENCRYPTED",
];

/// A checked client certificate: the parsed chain and key, and the PEM text they came from (mysql_async takes
/// the files' contents and parses them itself).
pub(crate) struct ClientIdentity {
    pub(crate) chain: Vec<CertificateDer<'static>>,
    pub(crate) key: PrivateKeyDer<'static>,
    pub(crate) chain_pem: Vec<u8>,
    pub(crate) key_pem: Vec<u8>,
}

/// Reads and checks `certificate`'s files with the signing algorithms of `provider`.
pub(crate) fn load(
    certificate: &ClientCertificate,
    provider: &CryptoProvider,
) -> Result<ClientIdentity, DriverError> {
    let cert_file = certificate.cert_file.as_path();
    let key_file = certificate.key_file.as_path();
    let chain_pem = read(cert_file, "client certificate")?;
    let chain = parse_chain(&chain_pem, cert_file)?;
    let key_pem = read(key_file, "client key")?;
    let key = parse_key(&key_pem, key_file)?;
    check_pair(&chain, &key, provider, cert_file, key_file)?;
    Ok(ClientIdentity {
        chain,
        key,
        chain_pem,
        key_pem,
    })
}

fn read(file: &Path, what: &str) -> Result<Vec<u8>, DriverError> {
    std::fs::read(file).map_err(|error| {
        client_certificate_error(format!(
            "could not read the {what} file {}: {error}",
            file.display()
        ))
    })
}

fn parse_chain(pem: &[u8], file: &Path) -> Result<Vec<CertificateDer<'static>>, DriverError> {
    let chain = CertificateDer::pem_slice_iter(pem)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| {
            client_certificate_error(format!(
                "could not read the client certificate file {}: {error}",
                file.display()
            ))
        })?;
    if chain.is_empty() {
        return Err(client_certificate_error(format!(
            "the client certificate file {} holds no PEM certificate",
            file.display()
        )));
    }
    Ok(chain)
}

fn parse_key(pem: &[u8], file: &Path) -> Result<PrivateKeyDer<'static>, DriverError> {
    let text = String::from_utf8_lossy(pem);
    if ENCRYPTED_MARKERS.iter().any(|marker| text.contains(marker)) {
        return Err(client_certificate_error(format!(
            "the client key {} is encrypted, and Oxbow does not support encrypted keys. Save it without a \
             passphrase (for example `openssl pkey -in encrypted.key -out client.key`) and choose that file",
            file.display()
        )));
    }
    PrivateKeyDer::from_pem_slice(pem).map_err(|error| {
        let reason = match error {
            pem::Error::NoItemsFound => {
                "it holds no PEM private key (PKCS#8, PKCS#1 RSA or SEC1 EC)".to_owned()
            }
            other => other.to_string(),
        };
        client_certificate_error(format!(
            "could not read the client key {}: {reason}",
            file.display()
        ))
    })
}

fn check_pair(
    chain: &[CertificateDer<'static>],
    key: &PrivateKeyDer<'static>,
    provider: &CryptoProvider,
    cert_file: &Path,
    key_file: &Path,
) -> Result<(), DriverError> {
    match CertifiedKey::from_der(chain.to_vec(), key.clone_key(), provider) {
        Ok(_) => Ok(()),
        Err(RustlsError::InconsistentKeys(InconsistentKeys::KeyMismatch)) => {
            Err(client_certificate_error(format!(
                "the client key {} does not belong to the certificate {}",
                key_file.display(),
                cert_file.display()
            )))
        }
        Err(error) => Err(client_certificate_error(format!(
            "could not use the client key {}: {error}",
            key_file.display()
        ))),
    }
}

/// rustls' text for an alert the server sent (`rustls::Error::AlertReceived`), as the drivers pass it on.
const ALERT_RECEIVED: &str = "received fatal alert: ";

/// The alerts a server sends about the client's certificate, and what each one means for the user. A server
/// checks no other certificate, so these always point at the client's.
const CERTIFICATE_ALERTS: [(&str, &str); 7] = [
    ("UnknownCA", "it is not signed by a CA the server trusts"),
    ("CertificateExpired", "it has expired or is not valid yet"),
    ("CertificateRevoked", "it has been revoked"),
    (
        "BadCertificate",
        "it is malformed or its signature is wrong",
    ),
    (
        "UnsupportedCertificate",
        "the server does not accept its type",
    ),
    ("CertificateUnknown", "the server could not accept it"),
    (
        "CertificateRequired",
        "the server requires one and none was sent",
    ),
];

/// The handshake failure in `message` as a `DriverError::ClientCertificate`, when the server's TLS alert says it
/// refused the client certificate; `None` for any other error, which keeps its own mapping.
pub(crate) fn rejected_by_server(message: &str) -> Option<DriverError> {
    let (_, alert) = message.split_once(ALERT_RECEIVED)?;
    let (_, reason) = CERTIFICATE_ALERTS
        .iter()
        .find(|(name, _)| alert.starts_with(name))?;
    Some(client_certificate_error(format!(
        "the server rejected the client certificate: {reason} ({ALERT_RECEIVED}{alert})"
    )))
}

fn client_certificate_error(message: String) -> DriverError {
    DriverError::ClientCertificate { message }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::{Path, PathBuf};

    use rustls::pki_types::PrivateKeyDer;

    use super::{ClientIdentity, load, rejected_by_server};
    use crate::domain::{ClientCertificate, DriverError};

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/tls")
            .join(name)
    }

    fn load_pair(cert: PathBuf, key: PathBuf) -> Result<ClientIdentity, DriverError> {
        let provider = rustls::crypto::ring::default_provider();
        load(
            &ClientCertificate {
                cert_file: cert,
                key_file: key,
            },
            &provider,
        )
    }

    fn load_fixtures(cert: &str, key: &str) -> Result<ClientIdentity, DriverError> {
        load_pair(fixture(cert), fixture(key))
    }

    fn message(result: Result<ClientIdentity, DriverError>) -> String {
        match result {
            Err(DriverError::ClientCertificate { message }) => message,
            Err(other) => panic!("expected a client certificate error, got {other:?}"),
            Ok(_) => panic!("expected a client certificate error, got an identity"),
        }
    }

    fn file_with(contents: &str) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().expect("a temp file");
        file.write_all(contents.as_bytes()).expect("written");
        file
    }

    #[test]
    fn reads_a_pkcs8_key() {
        let identity = load_fixtures("client.crt", "client.key").expect("a valid pair");

        assert_eq!(identity.chain.len(), 1);
        assert!(matches!(identity.key, PrivateKeyDer::Pkcs8(_)));
        assert!(!identity.chain_pem.is_empty() && !identity.key_pem.is_empty());
    }

    #[test]
    fn reads_a_pkcs1_rsa_key() {
        let identity = load_fixtures("client.crt", "client-pkcs1.key").expect("a valid pair");

        assert!(matches!(identity.key, PrivateKeyDer::Pkcs1(_)));
    }

    #[test]
    fn reads_a_sec1_ec_key() {
        let identity = load_fixtures("client-ec.crt", "client-ec.key").expect("a valid pair");

        assert!(matches!(identity.key, PrivateKeyDer::Sec1(_)));
    }

    #[test]
    fn keeps_the_chain_that_follows_the_certificate() {
        let mut pem = std::fs::read_to_string(fixture("client.crt")).unwrap();
        pem.push_str(&std::fs::read_to_string(fixture("client-ca.crt")).unwrap());
        let chain = file_with(&pem);

        let identity =
            load_pair(chain.path().to_owned(), fixture("client.key")).expect("a valid pair");

        assert_eq!(identity.chain.len(), 2);
    }

    #[test]
    fn an_encrypted_key_is_refused_as_unsupported() {
        let message = message(load_fixtures("client.crt", "client-encrypted.key"));

        assert!(message.contains("is encrypted"), "{message}");
        assert!(message.contains("client-encrypted.key"), "{message}");
    }

    #[test]
    fn a_legacy_encrypted_pem_key_is_refused_as_unsupported() {
        let legacy = file_with(
            "-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,00\n\nAAAA\n\
             -----END RSA PRIVATE KEY-----\n",
        );

        let message = message(load_pair(fixture("client.crt"), legacy.path().to_owned()));

        assert!(message.contains("is encrypted"), "{message}");
    }

    #[test]
    fn a_key_of_another_certificate_is_a_mismatch() {
        let message = message(load_fixtures("client.crt", "client-ec.key"));

        assert!(message.contains("does not belong"), "{message}");
    }

    #[test]
    fn a_missing_certificate_file_names_the_file() {
        let message = message(load_pair(
            PathBuf::from("/nonexistent/oxbow-client.crt"),
            fixture("client.key"),
        ));

        assert!(
            message.contains("/nonexistent/oxbow-client.crt"),
            "{message}"
        );
    }

    #[test]
    fn a_missing_key_file_names_the_file() {
        let message = message(load_pair(
            fixture("client.crt"),
            PathBuf::from("/nonexistent/oxbow-client.key"),
        ));

        assert!(
            message.contains("/nonexistent/oxbow-client.key"),
            "{message}"
        );
    }

    #[test]
    fn a_certificate_file_without_certificates_is_refused() {
        let message = message(load_pair(fixture("client.key"), fixture("client.key")));

        assert!(message.contains("no PEM certificate"), "{message}");
    }

    #[test]
    fn a_certificate_alert_from_the_server_is_a_rejected_certificate() {
        let error = rejected_by_server(
            "error communicating with the server: received fatal alert: UnknownCA",
        );

        assert!(
            matches!(&error, Some(DriverError::ClientCertificate { message })
                if message.contains("server rejected") && message.contains("not signed by a CA")),
            "{error:?}"
        );
    }

    #[test]
    fn other_alerts_and_errors_keep_their_own_mapping() {
        assert_eq!(
            rejected_by_server("received fatal alert: HandshakeFailure"),
            None
        );
        assert_eq!(rejected_by_server("Connection refused (os error 61)"), None);
    }

    #[test]
    fn a_key_file_without_a_key_is_refused() {
        let message = message(load_fixtures("client.crt", "client.crt"));

        assert!(message.contains("no PEM private key"), "{message}");
    }
}
