//! The administration SQL that differs between engines: the catalog reads and the statements that change
//! databases, users and privileges. Supporting a new server engine means a new implementation and its place in
//! [`crate::dialects`]; an engine without a server (SQLite) has none.

use crate::domain::Cell;

use super::error::AdminRefusal;
use super::mysql::MySqlAdmin;
use super::postgres::PostgresAdmin;
use super::types::{AdminOptions, GrantScope, UserRef};

/// Grant or revoke: the same target, mirrored keywords.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GrantAction {
    Grant,
    Revoke,
}

pub(crate) trait AdminDialect: Sync {
    /// Quotes an identifier by the engine's rules.
    fn quote(&self, name: &str) -> String;
    /// A string literal holding `text` exactly.
    fn literal(&self, text: &str) -> String;

    /// The server's sessions except the one reading them. Columns: id, user, database, client, application,
    /// state, seconds, query.
    fn processes_sql(&self) -> &'static str;
    /// One row with one flag: whether the login sees every session in full.
    fn sees_all_processes_sql(&self) -> &'static str;
    /// Stops the statement session `id` runs. A row whose first cell is `false` means there was no such
    /// session; no row means the engine does not say.
    fn cancel_sql(&self, id: i64) -> String;
    /// Ends session `id`, with the same answer as [`AdminDialect::cancel_sql`].
    fn kill_sql(&self, id: i64) -> String;

    /// The users, sorted. Columns: name, host, can login, superuser, can create databases, can create roles,
    /// member of (an array); a column the engine has no answer for is `NULL`.
    fn users_sql(&self) -> &'static str;
    /// The queries that list one user's privileges, each taking [`AdminDialect::grantee_params`]. Columns:
    /// scope (`global`, `database`, `schema`, `table`, `defaultTables`), database, schema, table, owner,
    /// privilege.
    fn grants_sql(&self) -> &'static [&'static str];
    fn grantee_params(&self, user: &UserRef) -> Vec<Cell>;

    fn options(&self) -> AdminOptions;
    /// The longest database name the engine keeps, in bytes.
    fn max_database_name(&self) -> usize;
    fn create_database(&self, name: &str, owner: Option<&str>, encoding: Option<&str>) -> String;
    fn drop_database(&self, name: &str) -> String;

    /// `user` written as the target of `CREATE USER`, `GRANT ... TO` and the rest.
    fn account(&self, user: &UserRef) -> String;
    /// A user that can log in with `password` (already a literal).
    fn create_user(&self, account: &str, password: &str) -> String;
    fn set_password(&self, account: &str, password: &str) -> String;
    fn drop_user(&self, account: &str) -> String;
    /// `GRANT privileges ON scope TO account` or its `REVOKE`; `privileges` is the comma-separated list.
    fn privilege_statement(
        &self,
        action: GrantAction,
        account: &str,
        scope: &GrantScope,
        privileges: &str,
    ) -> Result<String, AdminRefusal>;
    /// What lets `account` read the tables and views of `schemas` (PostgreSQL schemas of `database`, or MySQL
    /// databases) and nothing else, now and, on PostgreSQL, for the tables the creating login adds later.
    fn read_only_grants(&self, account: &str, database: &str, schemas: &[String]) -> Vec<String>;
    /// Whether user changes run in one transaction (PostgreSQL); MySQL commits each one.
    fn transactional_users(&self) -> bool;
}

pub(crate) const POSTGRES_ADMIN: &dyn AdminDialect = &PostgresAdmin;
pub(crate) const MYSQL_ADMIN: &dyn AdminDialect = &MySqlAdmin;

/// `values` as owned strings, for the options lists.
pub(super) fn owned(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}
