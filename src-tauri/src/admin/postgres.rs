//! PostgreSQL administration: `pg_stat_activity`, roles and their ACLs, `CREATE DATABASE`, `GRANT`.

use crate::domain::Cell;
use crate::edits::POSTGRES_STATEMENTS;

use super::dialect::{AdminDialect, GrantAction, owned};
use super::error::AdminRefusal;
use super::types::{AdminOptions, GrantScope, ScopeKind, ScopePrivileges, UserRef};

pub(super) struct PostgresAdmin;

/// Client backends only (not autovacuum or the WAL writer), without the session reading them. The time is
/// how long the query has run for an active session, and how long it has been in its state otherwise.
const PROCESSES_SQL: &str = r"
SELECT a.pid::bigint,
  a.usename::text,
  a.datname::text,
  CASE
    WHEN a.client_addr IS NOT NULL THEN pg_catalog.host(a.client_addr) || ':' || a.client_port
    WHEN a.client_port = -1 THEN 'local socket'
  END,
  NULLIF(a.application_name, '')::text,
  a.state::text,
  floor(EXTRACT(EPOCH FROM now() - CASE WHEN a.state = 'active' THEN a.query_start ELSE a.state_change END))::bigint,
  NULLIF(a.query, '')::text
FROM pg_catalog.pg_stat_activity a
WHERE a.backend_type = 'client backend' AND a.pid <> pg_catalog.pg_backend_pid()
ORDER BY a.pid
";

/// Superusers and members of `pg_read_all_stats` see every session's query; others only their own.
const SEES_ALL_SQL: &str = r"
SELECT r.rolsuper OR pg_catalog.pg_has_role(current_user, 'pg_read_all_stats', 'USAGE')
FROM pg_catalog.pg_roles r
WHERE r.rolname = current_user
";

/// Roles, without the predefined `pg_*` ones.
const USERS_SQL: &str = r"
SELECT r.rolname::text, NULL::text, r.rolcanlogin, r.rolsuper, r.rolcreatedb, r.rolcreaterole,
  ARRAY(
    SELECT g.rolname::text FROM pg_catalog.pg_auth_members m
    JOIN pg_catalog.pg_roles g ON g.oid = m.roleid
    WHERE m.member = r.oid ORDER BY 1
  )
FROM pg_catalog.pg_roles r
WHERE r.rolname !~ '^pg_'
ORDER BY r.rolname
";

/// What role `$1` was granted explicitly: on every database, and on the schemas, tables and default
/// privileges of the current one (the only database whose catalog a session reads). System schemas are left
/// out, like the sidebar leaves them out.
const GRANTS_SQL: &str = r"
WITH grantee AS (SELECT oid FROM pg_catalog.pg_roles WHERE rolname = $1)
SELECT 'database'::text, d.datname::text, NULL::text, NULL::text, NULL::text, a.privilege_type::text
FROM pg_catalog.pg_database d, LATERAL pg_catalog.aclexplode(d.datacl) a, grantee g
WHERE a.grantee = g.oid
UNION ALL
SELECT 'schema', NULL, n.nspname::text, NULL, NULL, a.privilege_type::text
FROM pg_catalog.pg_namespace n, LATERAL pg_catalog.aclexplode(n.nspacl) a, grantee g
WHERE a.grantee = g.oid AND n.nspname <> 'information_schema' AND n.nspname !~ '^pg_'
UNION ALL
SELECT 'table', NULL, n.nspname::text, c.relname::text, NULL, a.privilege_type::text
FROM pg_catalog.pg_class c
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace,
LATERAL pg_catalog.aclexplode(c.relacl) a, grantee g
WHERE a.grantee = g.oid AND c.relkind IN ('r', 'p', 'v', 'm', 'f')
  AND n.nspname <> 'information_schema' AND n.nspname !~ '^pg_'
UNION ALL
SELECT 'defaultTables', NULL, n.nspname::text, NULL, pg_catalog.pg_get_userbyid(d.defaclrole)::text,
  a.privilege_type::text
FROM pg_catalog.pg_default_acl d
LEFT JOIN pg_catalog.pg_namespace n ON n.oid = d.defaclnamespace,
LATERAL pg_catalog.aclexplode(d.defaclacl) a, grantee g
WHERE a.grantee = g.oid AND d.defaclobjtype = 'r'
";

/// Server encodings a new database can take; `UTF8` first, as the usual choice.
const ENCODINGS: [&str; 10] = [
    "UTF8",
    "SQL_ASCII",
    "LATIN1",
    "LATIN2",
    "LATIN9",
    "WIN1250",
    "WIN1251",
    "WIN1252",
    "EUC_JP",
    "EUC_KR",
];
const DATABASE_PRIVILEGES: [&str; 3] = ["CONNECT", "CREATE", "TEMPORARY"];
const SCHEMA_PRIVILEGES: [&str; 2] = ["USAGE", "CREATE"];
const TABLE_PRIVILEGES: [&str; 7] = [
    "SELECT",
    "INSERT",
    "UPDATE",
    "DELETE",
    "TRUNCATE",
    "REFERENCES",
    "TRIGGER",
];

/// PostgreSQL keeps names of up to 63 bytes (`NAMEDATALEN - 1`).
const MAX_NAME: usize = 63;

impl AdminDialect for PostgresAdmin {
    fn quote(&self, name: &str) -> String {
        POSTGRES_STATEMENTS.quote_identifier(name)
    }

    fn literal(&self, text: &str) -> String {
        POSTGRES_STATEMENTS.string_literal(text)
    }

    fn processes_sql(&self) -> &'static str {
        PROCESSES_SQL
    }

    fn sees_all_processes_sql(&self) -> &'static str {
        SEES_ALL_SQL
    }

    fn cancel_sql(&self, id: i64) -> String {
        format!("SELECT pg_catalog.pg_cancel_backend({id}::int)")
    }

    fn kill_sql(&self, id: i64) -> String {
        format!("SELECT pg_catalog.pg_terminate_backend({id}::int)")
    }

    fn users_sql(&self) -> &'static str {
        USERS_SQL
    }

    fn grants_sql(&self) -> &'static [&'static str] {
        &[GRANTS_SQL]
    }

    fn grantee_params(&self, user: &UserRef) -> Vec<Cell> {
        vec![Cell::Text(user.name.clone())]
    }

    fn options(&self) -> AdminOptions {
        let tables = || ScopePrivileges {
            scope: ScopeKind::Table,
            privileges: owned(&TABLE_PRIVILEGES),
        };
        AdminOptions {
            encodings: owned(&ENCODINGS),
            database_owner: true,
            user_hosts: false,
            scopes: vec![
                ScopePrivileges {
                    scope: ScopeKind::Database,
                    privileges: owned(&DATABASE_PRIVILEGES),
                },
                ScopePrivileges {
                    scope: ScopeKind::Schema,
                    privileges: owned(&SCHEMA_PRIVILEGES),
                },
                tables(),
                ScopePrivileges {
                    scope: ScopeKind::AllTables,
                    ..tables()
                },
                ScopePrivileges {
                    scope: ScopeKind::DefaultTables,
                    ..tables()
                },
            ],
        }
    }

    fn max_database_name(&self) -> usize {
        MAX_NAME
    }

    /// An encoding other than the default needs `template0`: `template1` may hold data in its own encoding.
    fn create_database(&self, name: &str, owner: Option<&str>, encoding: Option<&str>) -> String {
        let mut sql = format!("CREATE DATABASE {}", self.quote(name));
        if let Some(owner) = owner {
            sql.push_str(&format!(" OWNER {}", self.quote(owner)));
        }
        if let Some(encoding) = encoding {
            sql.push_str(&format!(
                " ENCODING {} TEMPLATE template0",
                self.literal(encoding)
            ));
        }
        sql
    }

    fn drop_database(&self, name: &str) -> String {
        format!("DROP DATABASE {}", self.quote(name))
    }

    fn account(&self, user: &UserRef) -> String {
        self.quote(&user.name)
    }

    fn create_user(&self, account: &str, password: &str) -> String {
        format!("CREATE ROLE {account} LOGIN PASSWORD {password}")
    }

    fn set_password(&self, account: &str, password: &str) -> String {
        format!("ALTER ROLE {account} PASSWORD {password}")
    }

    fn drop_user(&self, account: &str) -> String {
        format!("DROP ROLE {account}")
    }

    fn privilege_statement(
        &self,
        action: GrantAction,
        account: &str,
        scope: &GrantScope,
        privileges: &str,
    ) -> Result<String, AdminRefusal> {
        let (verb, direction) = match action {
            GrantAction::Grant => ("GRANT", "TO"),
            GrantAction::Revoke => ("REVOKE", "FROM"),
        };
        let target = match scope {
            GrantScope::Global => return Err(AdminRefusal::UnsupportedScope),
            GrantScope::Database { database } => format!("DATABASE {}", self.quote(database)),
            GrantScope::Schema { schema } => format!("SCHEMA {}", self.quote(schema)),
            GrantScope::Table { schema, table } => {
                format!("TABLE {}.{}", self.quote(schema), self.quote(table))
            }
            GrantScope::AllTables { schema } => {
                format!("ALL TABLES IN SCHEMA {}", self.quote(schema))
            }
            GrantScope::DefaultTables { schema, owner } => {
                let in_schema = schema
                    .as_deref()
                    .map(|schema| format!(" IN SCHEMA {}", self.quote(schema)))
                    .unwrap_or_default();
                return Ok(format!(
                    "ALTER DEFAULT PRIVILEGES FOR ROLE {}{in_schema} {verb} {privileges} ON TABLES {direction} {account}",
                    self.quote(owner)
                ));
            }
        };
        Ok(format!(
            "{verb} {privileges} ON {target} {direction} {account}"
        ))
    }

    fn read_only_grants(&self, account: &str, database: &str, schemas: &[String]) -> Vec<String> {
        let mut statements = vec![format!(
            "GRANT CONNECT ON DATABASE {} TO {account}",
            self.quote(database)
        )];
        for schema in schemas.iter().map(|schema| self.quote(schema)) {
            statements.push(format!("GRANT USAGE ON SCHEMA {schema} TO {account}"));
            statements.push(format!(
                "GRANT SELECT ON ALL TABLES IN SCHEMA {schema} TO {account}"
            ));
            statements.push(format!(
                "ALTER DEFAULT PRIVILEGES IN SCHEMA {schema} GRANT SELECT ON TABLES TO {account}"
            ));
        }
        statements
    }

    fn transactional_users(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_database_with_an_encoding_starts_from_template0() {
        assert_eq!(
            PostgresAdmin.create_database("Shop", Some("app"), Some("LATIN1")),
            "CREATE DATABASE \"Shop\" OWNER \"app\" ENCODING 'LATIN1' TEMPLATE template0"
        );
        assert_eq!(
            PostgresAdmin.create_database("shop", None, None),
            "CREATE DATABASE \"shop\""
        );
    }

    #[test]
    fn grants_name_their_target_by_kind() {
        let grant = |scope: GrantScope| {
            PostgresAdmin
                .privilege_statement(GrantAction::Grant, "\"r\"", &scope, "SELECT, INSERT")
                .unwrap()
        };

        assert_eq!(
            grant(GrantScope::Table {
                schema: "public".into(),
                table: "or\"ders".into()
            }),
            "GRANT SELECT, INSERT ON TABLE \"public\".\"or\"\"ders\" TO \"r\""
        );
        assert_eq!(
            grant(GrantScope::AllTables {
                schema: "sales".into()
            }),
            "GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA \"sales\" TO \"r\""
        );
    }

    #[test]
    fn default_privileges_are_revoked_for_the_owner_that_set_them() {
        let scope = GrantScope::DefaultTables {
            schema: Some("public".into()),
            owner: "app".into(),
        };

        assert_eq!(
            PostgresAdmin
                .privilege_statement(GrantAction::Revoke, "\"r\"", &scope, "SELECT")
                .unwrap(),
            "ALTER DEFAULT PRIVILEGES FOR ROLE \"app\" IN SCHEMA \"public\" REVOKE SELECT ON TABLES FROM \"r\""
        );
    }

    #[test]
    fn there_are_no_server_wide_privileges() {
        assert_eq!(
            PostgresAdmin.privilege_statement(
                GrantAction::Grant,
                "\"r\"",
                &GrantScope::Global,
                "X"
            ),
            Err(AdminRefusal::UnsupportedScope)
        );
    }
}
