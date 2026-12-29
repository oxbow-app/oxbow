//! Checks on what the user typed before any SQL is built from it. Names are always quoted by the engine's rules
//! as well; these checks give a clear refusal instead of a server error, and keep privilege names, which are
//! written into the statement as keywords, to plain words.

use super::error::AdminRefusal;
use super::types::{GrantScope, UserRef};

/// The longest new user name both engines take (MySQL's limit; PostgreSQL allows 63).
pub const MAX_USER_NAME_LEN: usize = 32;
/// The longest MySQL host part of an account.
const MAX_HOST_LEN: usize = 255;
/// What a preview shows in place of a password, so the password never appears on screen.
pub const PASSWORD_PLACEHOLDER: &str = "********";

/// A new user name that needs no quoting rules of its own in either engine: letters, digits and underscores,
/// starting with a letter or an underscore.
pub fn is_plain_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    name.len() <= MAX_USER_NAME_LEN
        && (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|char| char.is_ascii_alphanumeric() || char == '_')
}

/// A user name for a new account, and its host when the engine has hosts.
pub(super) fn check_new_user(user: &UserRef) -> Result<(), AdminRefusal> {
    if !is_plain_name(&user.name) {
        return Err(AdminRefusal::InvalidUserName);
    }
    check_host(user)
}

/// The host of an existing or new account: when given, not empty and not too long.
pub(super) fn check_host(user: &UserRef) -> Result<(), AdminRefusal> {
    let Some(host) = &user.host else {
        return Ok(());
    };
    if host.trim().is_empty() || host.len() > MAX_HOST_LEN {
        return Err(AdminRefusal::InvalidHost);
    }
    Ok(())
}

pub(super) fn check_password(password: &str) -> Result<(), AdminRefusal> {
    if password.is_empty() {
        return Err(AdminRefusal::EmptyPassword);
    }
    Ok(())
}

/// A database name: not blank, and within the engine's length limit in bytes.
pub(super) fn check_database_name(name: &str, max_len: usize) -> Result<(), AdminRefusal> {
    if name.trim().is_empty() || name.len() > max_len || name.contains('\0') {
        return Err(AdminRefusal::InvalidDatabaseName);
    }
    Ok(())
}

/// At least one privilege, each upper-case words joined by single spaces (`SELECT`, `CREATE VIEW`,
/// `REPLICATION_SLAVE_ADMIN`): nothing that could end the keyword list.
pub(super) fn check_privileges(privileges: &[String]) -> Result<(), AdminRefusal> {
    let is_word = |word: &str| {
        !word.is_empty()
            && word
                .chars()
                .all(|char| char.is_ascii_uppercase() || char == '_')
    };
    let valid = !privileges.is_empty()
        && privileges
            .iter()
            .all(|privilege| privilege.split(' ').all(is_word));
    if !valid {
        return Err(AdminRefusal::InvalidPrivileges);
    }
    Ok(())
}

/// Every name in `scope` is filled in.
pub(super) fn check_scope(scope: &GrantScope) -> Result<(), AdminRefusal> {
    let names: Vec<&str> = match scope {
        GrantScope::Global => Vec::new(),
        GrantScope::Database { database } => vec![database],
        GrantScope::Schema { schema } | GrantScope::AllTables { schema } => vec![schema],
        GrantScope::Table { schema, table } => vec![schema, table],
        GrantScope::DefaultTables { schema, owner } => {
            let mut names = vec![owner.as_str()];
            names.extend(schema.as_deref());
            names
        }
    };
    if names.iter().any(|name| name.trim().is_empty()) {
        return Err(AdminRefusal::EmptyScope);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn privileges(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn names_that_would_need_quoting_rules_are_not_plain() {
        for name in ["", "1agent", "agent-x", "a'b", "agent x", &"a".repeat(33)] {
            assert!(!is_plain_name(name), "{name}");
        }
        assert!(is_plain_name("_report_reader2"));
    }

    #[test]
    fn privilege_names_are_upper_case_words() {
        assert_eq!(
            check_privileges(&privileges(&["SELECT", "CREATE VIEW", "SET_USER_ID"])),
            Ok(())
        );
        for bad in [
            &[][..],
            &["select"][..],
            &["SELECT; DROP"][..],
            &["CREATE  VIEW"][..],
        ] {
            assert_eq!(
                check_privileges(&privileges(bad)),
                Err(AdminRefusal::InvalidPrivileges),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_scope_must_name_its_objects() {
        let scope = GrantScope::Table {
            schema: "public".into(),
            table: " ".into(),
        };

        assert_eq!(check_scope(&scope), Err(AdminRefusal::EmptyScope));
        assert_eq!(check_scope(&GrantScope::Global), Ok(()));
    }

    #[test]
    fn a_database_name_fits_the_engine() {
        assert_eq!(check_database_name("shop", 63), Ok(()));
        assert_eq!(
            check_database_name(&"a".repeat(64), 63),
            Err(AdminRefusal::InvalidDatabaseName)
        );
        assert_eq!(
            check_database_name("  ", 63),
            Err(AdminRefusal::InvalidDatabaseName)
        );
    }
}
