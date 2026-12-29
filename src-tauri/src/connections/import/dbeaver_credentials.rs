//! DBeaver's `credentials-config.json`: the users and passwords of a project's connections, AES-128-CBC
//! encrypted under a key built into DBeaver (the same in every install), with the IV in the first 16 bytes.
//! The plain text is JSON: `{ "<connection id>": { "#connection": { "user", "password" },
//! "network/ssh_tunnel": { "user", "password" } } }`.
//!
//! A project protected by a master password, or a version that keeps credentials in the system's secure
//! storage, does not decrypt with the built-in key; its connections then come without passwords.

use std::collections::HashMap;

use aes::Aes128;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
use serde_json::Value;

/// DBeaver's built-in key (`DefaultSecureStorage`).
const KEY: [u8; 16] = [
    0xba, 0xbb, 0x4a, 0x9f, 0x77, 0x4a, 0xb8, 0x53, 0xc9, 0x6c, 0x2d, 0x65, 0x3d, 0xfe, 0x54, 0x4a,
];
const IV_LENGTH: usize = 16;

/// The user and password DBeaver saved for one part of a connection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Credentials {
    pub user: Option<String>,
    pub password: Option<String>,
}

/// The credentials of each connection, by connection id: the database's and the SSH tunnel's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectCredentials {
    pub database: HashMap<String, Credentials>,
    pub ssh: HashMap<String, Credentials>,
}

/// Decrypts and reads the file's bytes; `None` when they do not decrypt with the built-in key or are not the
/// expected JSON.
pub fn read(bytes: &[u8]) -> Option<ProjectCredentials> {
    let (iv, encrypted) = bytes.split_at_checked(IV_LENGTH)?;
    let mut buffer = encrypted.to_vec();
    let plain = cbc::Decryptor::<Aes128>::new_from_slices(&KEY, iv)
        .ok()?
        .decrypt_padded::<Pkcs7>(&mut buffer)
        .ok()?;
    let json: Value = serde_json::from_slice(plain).ok()?;
    let mut credentials = ProjectCredentials::default();
    for (id, parts) in json.as_object()? {
        if let Some(database) = parts.get("#connection") {
            credentials
                .database
                .insert(id.clone(), credentials_of(database));
        }
        if let Some(ssh) = parts.get("network/ssh_tunnel") {
            credentials.ssh.insert(id.clone(), credentials_of(ssh));
        }
    }
    Some(credentials)
}

fn credentials_of(value: &Value) -> Credentials {
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
    };
    Credentials {
        user: text("user"),
        password: text("password"),
    }
}

/// Encrypts `json` as DBeaver does, for tests that write a credentials file.
#[cfg(test)]
pub fn encrypt(json: &str) -> Vec<u8> {
    use cbc::cipher::BlockModeEncrypt;
    let iv = [7u8; IV_LENGTH];
    let mut buffer = json.as_bytes().to_vec();
    let length = buffer.len();
    buffer.resize(length + IV_LENGTH, 0);
    let encrypted = cbc::Encryptor::<Aes128>::new_from_slices(&KEY, &iv)
        .unwrap()
        .encrypt_padded::<Pkcs7>(&mut buffer, length)
        .unwrap()
        .to_vec();
    [iv.to_vec(), encrypted].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_encrypted_with_the_built_in_key_gives_each_connections_credentials() {
        let bytes = encrypt(
            r##"{"postgres-jdbc-1":{"#connection":{"user":"app","password":"s3cret"},
                "network/ssh_tunnel":{"user":"deploy","password":"tunnel"}}}"##,
        );

        let credentials = read(&bytes).unwrap();

        assert_eq!(
            credentials.database["postgres-jdbc-1"],
            Credentials {
                user: Some("app".into()),
                password: Some("s3cret".into()),
            }
        );
        assert_eq!(
            credentials.ssh["postgres-jdbc-1"].password.as_deref(),
            Some("tunnel")
        );
    }

    #[test]
    fn bytes_that_do_not_decrypt_give_nothing() {
        assert_eq!(read(&[1; 40]), None);
        assert_eq!(read(b"short"), None);
    }
}
