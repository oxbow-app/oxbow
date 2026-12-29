//! What the session's login may do, from the catalog's privilege functions.

use async_trait::async_trait;

use crate::domain::{DriverError, LoginPrivileges};
use crate::drivers::LoginInspector;

use super::errors::{self, Phase};
use super::session::PostgresSession;

/// Whether the login can change rows of some table, and whether it can drop or alter some table, outside the
/// system schemas. `has_table_privilege` already counts superusers and `pg_write_all_data`; dropping or altering
/// needs ownership (or membership in the owner role), which superusers have over everything.
const LOGIN_SQL: &str = r#"
SELECT current_user::text,
  EXISTS (
    SELECT 1 FROM pg_catalog.pg_class c
    JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
    WHERE c.relkind IN ('r', 'p')
      AND n.nspname NOT IN ('pg_catalog', 'information_schema')
      AND n.nspname NOT LIKE 'pg\_toast%'
      AND pg_catalog.has_table_privilege(c.oid, 'INSERT, UPDATE, DELETE, TRUNCATE')
  ),
  r.rolsuper OR EXISTS (
    SELECT 1 FROM pg_catalog.pg_class c
    JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
    WHERE c.relkind IN ('r', 'p', 'v', 'm')
      AND n.nspname NOT IN ('pg_catalog', 'information_schema')
      AND n.nspname NOT LIKE 'pg\_toast%'
      AND pg_catalog.pg_has_role(c.relowner, 'USAGE')
  )
FROM pg_catalog.pg_roles r
WHERE r.rolname = current_user
"#;

#[async_trait]
impl LoginInspector for PostgresSession {
    async fn login_privileges(&self) -> Result<Option<LoginPrivileges>, DriverError> {
        let to_driver_error =
            |error: tokio_postgres::Error| errors::map_error(&error, Phase::Session);
        let row = self
            .client
            .query_one(LOGIN_SQL, &[])
            .await
            .map_err(to_driver_error)?;
        Ok(Some(LoginPrivileges {
            user: row.try_get(0).map_err(to_driver_error)?,
            writes_rows: Some(row.try_get(1).map_err(to_driver_error)?),
            changes_tables: Some(row.try_get(2).map_err(to_driver_error)?),
        }))
    }
}
