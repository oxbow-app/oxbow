//! The server's databases for the switcher, from `SHOW DATABASES` (which already lists only the databases the
//! user has some privilege on).

use async_trait::async_trait;
use mysql_async::prelude::Queryable;

use crate::domain::{DatabaseInfo, DriverError};
use crate::drivers::DatabaseCatalog;

use super::introspection::{HIDDEN_SCHEMAS, session_error};
use super::session::MySqlSession;

#[async_trait]
impl DatabaseCatalog for MySqlSession {
    async fn list_databases(&self) -> Result<Vec<DatabaseInfo>, DriverError> {
        // One lock for both queries, so `DATABASE()` belongs to the same moment as the listing.
        let mut conn = self.conn.lock().await;
        let names: Vec<String> = conn.query("SHOW DATABASES").await.map_err(session_error)?;
        let current: Option<Option<String>> = conn
            .query_first("SELECT DATABASE()")
            .await
            .map_err(session_error)?;
        Ok(describe(names, current.flatten().as_deref()))
    }
}

/// Flags the system databases and the current one, and sorts by name (byte order, so the result does not
/// depend on the server's collation).
fn describe(mut names: Vec<String>, current: Option<&str>) -> Vec<DatabaseInfo> {
    names.sort();
    names
        .into_iter()
        .map(|name| DatabaseInfo {
            is_system: HIDDEN_SCHEMAS.contains(&name.as_str()),
            is_current: current == Some(name.as_str()),
            name,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn system_databases_are_flagged() {
        let databases = describe(names(&["app", "mysql", "sys"]), None);

        let flags: Vec<bool> = databases.iter().map(|db| db.is_system).collect();
        assert_eq!(flags, [false, true, true]);
    }

    #[test]
    fn the_current_database_is_flagged() {
        let databases = describe(names(&["a", "b"]), Some("b"));

        let flags: Vec<bool> = databases.iter().map(|db| db.is_current).collect();
        assert_eq!(flags, [false, true]);
    }

    #[test]
    fn no_database_selected_flags_none() {
        let databases = describe(names(&["a"]), None);

        assert!(!databases[0].is_current);
    }

    #[test]
    fn names_are_sorted_in_byte_order() {
        let databases = describe(names(&["b", "B", "a"]), None);

        let sorted: Vec<&str> = databases.iter().map(|db| db.name.as_str()).collect();
        assert_eq!(sorted, ["B", "a", "b"]);
    }
}
