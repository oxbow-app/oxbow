//! The server's databases for the switcher, from `pg_database`.

use async_trait::async_trait;

use crate::domain::{DatabaseInfo, DriverError};
use crate::drivers::DatabaseCatalog;

use super::errors::{self, Phase};
use super::session::PostgresSession;

/// Non-template databases that accept connections and that the user may `CONNECT` to. Sorted with the
/// `C` collation so the order does not depend on the server's locale.
const DATABASES_SQL: &str = r#"
SELECT d.datname::text, d.datname = current_database()
FROM pg_catalog.pg_database d
WHERE NOT d.datistemplate
  AND d.datallowconn
  AND pg_catalog.has_database_privilege(d.oid, 'CONNECT')
ORDER BY d.datname::text COLLATE "C"
"#;

#[async_trait]
impl DatabaseCatalog for PostgresSession {
    async fn list_databases(&self) -> Result<Vec<DatabaseInfo>, DriverError> {
        let to_driver_error =
            |error: tokio_postgres::Error| errors::map_error(&error, Phase::Session);
        let rows = self
            .client
            .query(DATABASES_SQL, &[])
            .await
            .map_err(to_driver_error)?;
        rows.iter()
            .map(|row| {
                Ok(DatabaseInfo {
                    name: row.try_get(0)?,
                    // PostgreSQL has no system databases to hide: `postgres` is an ordinary one.
                    is_system: false,
                    is_current: row.try_get(1)?,
                })
            })
            .collect::<Result<Vec<_>, tokio_postgres::Error>>()
            .map_err(to_driver_error)
    }
}
