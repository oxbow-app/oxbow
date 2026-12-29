//! Database and user changes turned into statements. Pure: every input is checked here, before anything is
//! sent, so an invalid change touches nothing.

use crate::domain::EngineKind;

use super::dialect::{AdminDialect, GrantAction};
use super::error::AdminRefusal;
use super::script::AdminScript;
use super::types::{DatabaseChange, UserChange};
use super::validation::{
    PASSWORD_PLACEHOLDER, check_database_name, check_host, check_new_user, check_password,
    check_privileges, check_scope,
};
use crate::dialects::engine_dialect;

/// Whether the statements carry the real password or the placeholder a preview shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Password {
    Shown,
    Hidden,
}

/// What a read-only user is given access to: the session's current database and the schemas its login sees.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadableSchemas {
    pub database: String,
    pub schemas: Vec<String>,
}

/// The statement that makes `change`. It runs on its own: PostgreSQL refuses `CREATE DATABASE` in a
/// transaction, and MySQL commits it anyway.
pub(super) fn database_script(
    dialect: &dyn AdminDialect,
    change: &DatabaseChange,
) -> Result<AdminScript, AdminRefusal> {
    let options = dialect.options();
    match change {
        DatabaseChange::Create {
            name,
            owner,
            encoding,
        } => {
            check_database_name(name, dialect.max_database_name())?;
            let owner = owner
                .as_deref()
                .filter(|owner| options.database_owner && !owner.trim().is_empty());
            let encoding = encoding.as_deref().filter(|encoding| !encoding.is_empty());
            if encoding.is_some_and(|encoding| !options.encodings.iter().any(|e| e == encoding)) {
                return Err(AdminRefusal::UnknownEncoding);
            }
            Ok(AdminScript::single(
                dialect.create_database(name, owner, encoding),
            ))
        }
        DatabaseChange::Drop { name } => {
            check_database_name(name, dialect.max_database_name())?;
            Ok(AdminScript::single(dialect.drop_database(name)))
        }
    }
}

/// [`user_script`] on `engine`, for callers outside administration (the agents' read-only user).
pub fn user_change_script(
    engine: EngineKind,
    change: &UserChange,
    password: Password,
    readable: &ReadableSchemas,
) -> Result<AdminScript, AdminRefusal> {
    let dialect = engine_dialect(engine).admin.ok_or(AdminRefusal::NoServer)?;
    user_script(dialect, change, password, readable)
}

/// The statements that make `change`. `readable` is only read for a new read-only user.
pub(super) fn user_script(
    dialect: &dyn AdminDialect,
    change: &UserChange,
    password: Password,
    readable: &ReadableSchemas,
) -> Result<AdminScript, AdminRefusal> {
    let transactional = dialect.transactional_users();
    let literal = |text: &str| match password {
        Password::Shown => dialect.literal(text),
        Password::Hidden => dialect.literal(PASSWORD_PLACEHOLDER),
    };
    match change {
        UserChange::Create {
            user,
            password,
            read_only,
        } => {
            check_new_user(user)?;
            check_password(password)?;
            let account = dialect.account(user);
            let mut statements = vec![dialect.create_user(&account, &literal(password))];
            if *read_only {
                statements.extend(dialect.read_only_grants(
                    &account,
                    &readable.database,
                    &readable.schemas,
                ));
            }
            Ok(AdminScript {
                undo: (!transactional).then(|| dialect.drop_user(&account)),
                statements,
                transactional,
            })
        }
        UserChange::SetPassword { user, password } => {
            check_host(user)?;
            check_password(password)?;
            let account = dialect.account(user);
            Ok(AdminScript::single(
                dialect.set_password(&account, &literal(password)),
            ))
        }
        UserChange::Grant {
            user,
            scope,
            privileges,
        }
        | UserChange::Revoke {
            user,
            scope,
            privileges,
        } => {
            check_host(user)?;
            check_scope(scope)?;
            check_privileges(privileges)?;
            let action = if matches!(change, UserChange::Grant { .. }) {
                GrantAction::Grant
            } else {
                GrantAction::Revoke
            };
            let statement = dialect.privilege_statement(
                action,
                &dialect.account(user),
                scope,
                &privileges.join(", "),
            )?;
            Ok(AdminScript::single(statement))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admin::dialect::{MYSQL_ADMIN, POSTGRES_ADMIN};
    use crate::admin::types::{GrantScope, UserRef};

    fn new_user(read_only: bool) -> UserChange {
        UserChange::Create {
            user: UserRef {
                name: "report".into(),
                host: None,
            },
            password: "s3cret".into(),
            read_only,
        }
    }

    fn readable() -> ReadableSchemas {
        ReadableSchemas {
            database: "shop".into(),
            schemas: vec!["public".into()],
        }
    }

    #[test]
    fn a_preview_hides_the_password() {
        let dialect = POSTGRES_ADMIN;

        let script = user_script(dialect, &new_user(false), Password::Hidden, &readable()).unwrap();

        assert_eq!(
            script.statements,
            ["CREATE ROLE \"report\" LOGIN PASSWORD '********'"]
        );
    }

    #[test]
    fn a_read_only_postgres_user_reads_each_schema_in_one_transaction() {
        let dialect = POSTGRES_ADMIN;

        let script = user_script(dialect, &new_user(true), Password::Shown, &readable()).unwrap();

        assert!(script.transactional);
        assert_eq!(
            script.statements,
            [
                "CREATE ROLE \"report\" LOGIN PASSWORD 's3cret'",
                "GRANT CONNECT ON DATABASE \"shop\" TO \"report\"",
                "GRANT USAGE ON SCHEMA \"public\" TO \"report\"",
                "GRANT SELECT ON ALL TABLES IN SCHEMA \"public\" TO \"report\"",
                "ALTER DEFAULT PRIVILEGES IN SCHEMA \"public\" GRANT SELECT ON TABLES TO \"report\"",
            ]
        );
    }

    #[test]
    fn a_mysql_user_is_dropped_again_when_a_grant_fails() {
        let dialect = MYSQL_ADMIN;

        let script = user_script(dialect, &new_user(true), Password::Shown, &readable()).unwrap();

        assert!(!script.transactional);
        assert_eq!(script.undo.as_deref(), Some("DROP USER 'report'@'%'"));
        assert_eq!(
            script.statements[1],
            "GRANT SELECT, SHOW VIEW ON `public`.* TO 'report'@'%'"
        );
    }

    #[test]
    fn a_grant_with_no_privileges_is_refused() {
        let dialect = MYSQL_ADMIN;
        let change = UserChange::Grant {
            user: UserRef {
                name: "u".into(),
                host: Some("%".into()),
            },
            scope: GrantScope::Global,
            privileges: Vec::new(),
        };

        assert_eq!(
            user_script(dialect, &change, Password::Shown, &readable()),
            Err(AdminRefusal::InvalidPrivileges)
        );
    }

    #[test]
    fn an_encoding_the_engine_lacks_is_refused() {
        let dialect = POSTGRES_ADMIN;
        let change = DatabaseChange::Create {
            name: "shop".into(),
            owner: None,
            encoding: Some("KLINGON".into()),
        };

        assert_eq!(
            database_script(dialect, &change),
            Err(AdminRefusal::UnknownEncoding)
        );
    }

    #[test]
    fn mysql_ignores_an_owner() {
        let dialect = MYSQL_ADMIN;
        let change = DatabaseChange::Create {
            name: "shop".into(),
            owner: Some("app".into()),
            encoding: None,
        };

        assert_eq!(
            database_script(dialect, &change).unwrap().statements,
            ["CREATE DATABASE `shop`"]
        );
    }
}
