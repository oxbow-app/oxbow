//! MySQL and MariaDB administration: the process list, `user@host` accounts, `information_schema`'s privilege
//! tables, `KILL`, `GRANT`.

use crate::domain::Cell;
use crate::edits::MYSQL_STATEMENTS;

use super::dialect::{AdminDialect, GrantAction, owned};
use super::error::AdminRefusal;
use super::types::{AdminOptions, GrantScope, ScopeKind, ScopePrivileges, UserRef};

pub(super) struct MySqlAdmin;

/// `information_schema.PROCESSLIST` rather than `performance_schema`: both engines have it, and it needs no
/// instrumentation turned on. Background threads (`Daemon`) cannot be killed and are left out. Without the
/// `PROCESS` privilege it lists only the login's own sessions.
const PROCESSES_SQL: &str = r"
SELECT ID, USER, DB, HOST, NULL,
  CASE WHEN STATE IS NULL OR STATE = '' THEN COMMAND ELSE CONCAT(COMMAND, ': ', STATE) END,
  TIME, INFO
FROM information_schema.PROCESSLIST
WHERE ID <> CONNECTION_ID() AND COMMAND <> 'Daemon'
ORDER BY ID
";

/// Whether the account holds `PROCESS` (or `SUPER`) globally. `information_schema` writes the grantee as
/// `'user'@'host'`; both sides are converted to one character set, as the two come in different collations.
const SEES_ALL_SQL: &str = r"
SELECT EXISTS (
  SELECT 1 FROM information_schema.USER_PRIVILEGES
  WHERE PRIVILEGE_TYPE IN ('PROCESS', 'SUPER')
    AND CONVERT(GRANTEE USING utf8mb4) = CONVERT(CONCAT('''', SUBSTRING_INDEX(CURRENT_USER(), '@', 1),
      '''@''', SUBSTRING_INDEX(CURRENT_USER(), '@', -1), '''') USING utf8mb4)
)
";

/// Accounts from `mysql.user`, which needs `SELECT` on the `mysql` database; without it the server refuses.
const USERS_SQL: &str = r"
SELECT CAST(User AS CHAR), CAST(Host AS CHAR), NULL, Super_priv = 'Y', NULL, NULL, NULL
FROM mysql.user
ORDER BY User, Host
";

const GLOBAL_GRANTS_SQL: &str = r"
SELECT 'global', NULL, NULL, NULL, NULL, PRIVILEGE_TYPE
FROM information_schema.USER_PRIVILEGES
WHERE GRANTEE = ? AND PRIVILEGE_TYPE <> 'USAGE'
";
const DATABASE_GRANTS_SQL: &str = r"
SELECT 'database', TABLE_SCHEMA, NULL, NULL, NULL, PRIVILEGE_TYPE
FROM information_schema.SCHEMA_PRIVILEGES
WHERE GRANTEE = ?
ORDER BY TABLE_SCHEMA
";
const TABLE_GRANTS_SQL: &str = r"
SELECT 'table', NULL, TABLE_SCHEMA, TABLE_NAME, NULL, PRIVILEGE_TYPE
FROM information_schema.TABLE_PRIVILEGES
WHERE GRANTEE = ?
ORDER BY TABLE_SCHEMA, TABLE_NAME
";

/// Character sets a new database can take; `utf8mb4` first, as the usual choice.
const CHARACTER_SETS: [&str; 4] = ["utf8mb4", "latin1", "ascii", "binary"];
const TABLE_PRIVILEGES: [&str; 12] = [
    "SELECT",
    "INSERT",
    "UPDATE",
    "DELETE",
    "CREATE",
    "DROP",
    "ALTER",
    "INDEX",
    "CREATE VIEW",
    "SHOW VIEW",
    "TRIGGER",
    "REFERENCES",
];
const DATABASE_ONLY_PRIVILEGES: [&str; 6] = [
    "CREATE ROUTINE",
    "ALTER ROUTINE",
    "EXECUTE",
    "EVENT",
    "CREATE TEMPORARY TABLES",
    "LOCK TABLES",
];
const SERVER_ONLY_PRIVILEGES: [&str; 5] = [
    "PROCESS",
    "RELOAD",
    "SHOW DATABASES",
    "CREATE USER",
    "REPLICATION CLIENT",
];

/// MySQL and MariaDB keep database names of up to 64 characters.
const MAX_NAME: usize = 64;
/// The host a new account gets when none is given: any.
const ANY_HOST: &str = "%";

impl AdminDialect for MySqlAdmin {
    fn quote(&self, name: &str) -> String {
        MYSQL_STATEMENTS.quote_identifier(name)
    }

    fn literal(&self, text: &str) -> String {
        MYSQL_STATEMENTS.string_literal(text)
    }

    fn processes_sql(&self) -> &'static str {
        PROCESSES_SQL
    }

    fn sees_all_processes_sql(&self) -> &'static str {
        SEES_ALL_SQL
    }

    fn cancel_sql(&self, id: i64) -> String {
        format!("KILL QUERY {id}")
    }

    fn kill_sql(&self, id: i64) -> String {
        format!("KILL {id}")
    }

    fn users_sql(&self) -> &'static str {
        USERS_SQL
    }

    fn grants_sql(&self) -> &'static [&'static str] {
        &[GLOBAL_GRANTS_SQL, DATABASE_GRANTS_SQL, TABLE_GRANTS_SQL]
    }

    /// `information_schema` names the grantee `'user'@'host'`, quotes and all.
    fn grantee_params(&self, user: &UserRef) -> Vec<Cell> {
        let host = user.host.as_deref().unwrap_or(ANY_HOST);
        vec![Cell::Text(format!("'{}'@'{host}'", user.name))]
    }

    fn options(&self) -> AdminOptions {
        let table = owned(&TABLE_PRIVILEGES);
        let database = [table.clone(), owned(&DATABASE_ONLY_PRIVILEGES)].concat();
        let global = [database.clone(), owned(&SERVER_ONLY_PRIVILEGES)].concat();
        AdminOptions {
            encodings: owned(&CHARACTER_SETS),
            database_owner: false,
            user_hosts: true,
            scopes: vec![
                ScopePrivileges {
                    scope: ScopeKind::Global,
                    privileges: global,
                },
                ScopePrivileges {
                    scope: ScopeKind::Database,
                    privileges: database,
                },
                ScopePrivileges {
                    scope: ScopeKind::Table,
                    privileges: table,
                },
            ],
        }
    }

    fn max_database_name(&self) -> usize {
        MAX_NAME
    }

    /// MySQL databases have no owner; `encoding` is the character set.
    fn create_database(&self, name: &str, _owner: Option<&str>, encoding: Option<&str>) -> String {
        let mut sql = format!("CREATE DATABASE {}", self.quote(name));
        if let Some(charset) = encoding {
            sql.push_str(&format!(" CHARACTER SET {charset}"));
        }
        sql
    }

    fn drop_database(&self, name: &str) -> String {
        format!("DROP DATABASE {}", self.quote(name))
    }

    fn account(&self, user: &UserRef) -> String {
        let host = user.host.as_deref().unwrap_or(ANY_HOST);
        format!("{}@{}", self.literal(&user.name), self.literal(host))
    }

    fn create_user(&self, account: &str, password: &str) -> String {
        format!("CREATE USER {account} IDENTIFIED BY {password}")
    }

    fn set_password(&self, account: &str, password: &str) -> String {
        format!("ALTER USER {account} IDENTIFIED BY {password}")
    }

    fn drop_user(&self, account: &str) -> String {
        format!("DROP USER {account}")
    }

    fn privilege_statement(
        &self,
        action: GrantAction,
        account: &str,
        scope: &GrantScope,
        privileges: &str,
    ) -> Result<String, AdminRefusal> {
        let target = match scope {
            GrantScope::Global => "*.*".to_owned(),
            GrantScope::Database { database } => format!("{}.*", self.quote(database)),
            GrantScope::Table { schema, table } => {
                format!("{}.{}", self.quote(schema), self.quote(table))
            }
            GrantScope::Schema { .. }
            | GrantScope::AllTables { .. }
            | GrantScope::DefaultTables { .. } => return Err(AdminRefusal::UnsupportedScope),
        };
        Ok(match action {
            GrantAction::Grant => format!("GRANT {privileges} ON {target} TO {account}"),
            GrantAction::Revoke => format!("REVOKE {privileges} ON {target} FROM {account}"),
        })
    }

    fn read_only_grants(&self, account: &str, _database: &str, schemas: &[String]) -> Vec<String> {
        schemas
            .iter()
            .map(|schema| {
                format!(
                    "GRANT SELECT, SHOW VIEW ON {}.* TO {account}",
                    self.quote(schema)
                )
            })
            .collect()
    }

    fn transactional_users(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(host: Option<&str>) -> UserRef {
        UserRef {
            name: "o'neil".into(),
            host: host.map(str::to_owned),
        }
    }

    #[test]
    fn an_account_without_host_is_any_host() {
        assert_eq!(MySqlAdmin.account(&user(None)), "'o''neil'@'%'");
        assert_eq!(
            MySqlAdmin.account(&user(Some("10.0.%"))),
            "'o''neil'@'10.0.%'"
        );
    }

    #[test]
    fn database_privileges_apply_to_every_table_in_it() {
        let scope = GrantScope::Database {
            database: "shop".into(),
        };

        assert_eq!(
            MySqlAdmin
                .privilege_statement(GrantAction::Revoke, "'u'@'%'", &scope, "SELECT, SHOW VIEW")
                .unwrap(),
            "REVOKE SELECT, SHOW VIEW ON `shop`.* FROM 'u'@'%'"
        );
    }

    #[test]
    fn there_are_no_schemas_apart_from_databases() {
        let scope = GrantScope::Schema {
            schema: "shop".into(),
        };

        assert_eq!(
            MySqlAdmin.privilege_statement(GrantAction::Grant, "'u'@'%'", &scope, "SELECT"),
            Err(AdminRefusal::UnsupportedScope)
        );
    }

    #[test]
    fn a_new_database_takes_a_character_set() {
        assert_eq!(
            MySqlAdmin.create_database("shop", None, Some("utf8mb4")),
            "CREATE DATABASE `shop` CHARACTER SET utf8mb4"
        );
    }
}
