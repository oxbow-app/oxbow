//! A database login for agents that can only read, created by Oxbow with the connection's own login.
//!
//! Oxbow runs the statements itself instead of opening them in the editor: the password would otherwise land
//! in the query history and the saved query. It generates the password, and it goes straight to the Keychain
//! as the connection's MCP user, so nobody has to see or type it.

use crate::admin::{
    AdminRefusal, AdminScript, MAX_USER_NAME_LEN, Password, ReadableSchemas, UserChange, UserRef,
    user_change_script,
};
use crate::domain::EngineKind;

pub use crate::admin::PASSWORD_PLACEHOLDER;

const PASSWORD_LEN: usize = 24;
const PASSWORD_ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ReadOnlyUserError {
    #[error(
        "Use a name of up to {MAX_USER_NAME_LEN} letters, digits and underscores that starts with a letter or an underscore."
    )]
    InvalidName,
    #[error("SQLite has no logins: an agent reads the file with the access the file system gives.")]
    NoLogins,
    #[error("Could not generate a password: {0}")]
    Random(String),
}

/// The script that creates `user` with `password`, able to read the tables and views of `schemas` (PostgreSQL
/// schemas of `database`, or MySQL databases) and nothing else, now and, on PostgreSQL, for the tables the
/// creating login adds later. The same script the Users tab runs for a new read-only user.
pub fn read_only_user_script(
    engine: EngineKind,
    user: &str,
    password: &str,
    database: &str,
    schemas: &[String],
) -> Result<AdminScript, ReadOnlyUserError> {
    let change = UserChange::Create {
        user: UserRef {
            name: user.to_owned(),
            host: None,
        },
        password: password.to_owned(),
        read_only: true,
    };
    let readable = ReadableSchemas {
        database: database.to_owned(),
        schemas: schemas.to_vec(),
    };
    user_change_script(engine, &change, Password::Shown, &readable).map_err(|refusal| match refusal
    {
        AdminRefusal::NoServer => ReadOnlyUserError::NoLogins,
        _ => ReadOnlyUserError::InvalidName,
    })
}

/// A random password of letters and digits, which every engine takes in a literal without escaping.
pub fn generate_password() -> Result<String, ReadOnlyUserError> {
    let mut password = String::with_capacity(PASSWORD_LEN);
    let mut bytes = [0_u8; 64];
    while password.len() < PASSWORD_LEN {
        getrandom::fill(&mut bytes)
            .map_err(|error| ReadOnlyUserError::Random(error.to_string()))?;
        // Bytes past the last whole multiple of the alphabet's size would favor its first letters.
        let limit = 256 - 256 % PASSWORD_ALPHABET.len();
        password.extend(
            bytes
                .iter()
                .filter(|byte| usize::from(**byte) < limit)
                .map(|byte| {
                    char::from(PASSWORD_ALPHABET[usize::from(*byte) % PASSWORD_ALPHABET.len()])
                })
                .take(PASSWORD_LEN - password.len()),
        );
    }
    Ok(password)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schemas(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn postgres_grants_reading_each_schema_in_one_transaction() {
        let script = read_only_user_script(
            EngineKind::Postgres,
            "oxbow_agent",
            "secret",
            "shop",
            &schemas(&["public", "Sales"]),
        )
        .unwrap();
        assert!(script.transactional);
        assert_eq!(
            script.statements,
            [
                "CREATE ROLE \"oxbow_agent\" LOGIN PASSWORD 'secret'",
                "GRANT CONNECT ON DATABASE \"shop\" TO \"oxbow_agent\"",
                "GRANT USAGE ON SCHEMA \"public\" TO \"oxbow_agent\"",
                "GRANT SELECT ON ALL TABLES IN SCHEMA \"public\" TO \"oxbow_agent\"",
                "ALTER DEFAULT PRIVILEGES IN SCHEMA \"public\" GRANT SELECT ON TABLES TO \"oxbow_agent\"",
                "GRANT USAGE ON SCHEMA \"Sales\" TO \"oxbow_agent\"",
                "GRANT SELECT ON ALL TABLES IN SCHEMA \"Sales\" TO \"oxbow_agent\"",
                "ALTER DEFAULT PRIVILEGES IN SCHEMA \"Sales\" GRANT SELECT ON TABLES TO \"oxbow_agent\"",
            ]
        );
    }

    #[test]
    fn mysql_grants_reading_each_database_and_can_undo_the_user() {
        let script = read_only_user_script(
            EngineKind::MySql,
            "oxbow_agent",
            "secret",
            "",
            &schemas(&["shop"]),
        )
        .unwrap();
        assert!(!script.transactional);
        assert_eq!(
            script.statements,
            [
                "CREATE USER 'oxbow_agent'@'%' IDENTIFIED BY 'secret'",
                "GRANT SELECT, SHOW VIEW ON `shop`.* TO 'oxbow_agent'@'%'",
            ]
        );
        assert_eq!(script.undo.as_deref(), Some("DROP USER 'oxbow_agent'@'%'"));
    }

    #[test]
    fn names_that_would_need_quoting_rules_are_refused() {
        for name in ["", "1agent", "agent-x", "a'b", "agent x", &"a".repeat(33)] {
            assert_eq!(
                read_only_user_script(EngineKind::Postgres, name, "p", "db", &[]),
                Err(ReadOnlyUserError::InvalidName),
                "{name}"
            );
        }
    }

    #[test]
    fn sqlite_has_no_logins_to_create() {
        assert_eq!(
            read_only_user_script(EngineKind::Sqlite, "agent", "p", "db", &[]),
            Err(ReadOnlyUserError::NoLogins)
        );
    }

    #[test]
    fn passwords_are_long_random_letters_and_digits() {
        let first = generate_password().unwrap();
        assert_eq!(first.len(), PASSWORD_LEN);
        assert!(first.chars().all(|char| char.is_ascii_alphanumeric()));
        assert_ne!(first, generate_password().unwrap());
    }
}
