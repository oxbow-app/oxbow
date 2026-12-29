//! What server administration shows and changes: the server's sessions, its users and their privileges, and
//! the changes to databases and users the UI asks for.

use serde::{Deserialize, Serialize};

/// One session connected to the server, as `pg_stat_activity` or MySQL's process list shows it. Fields the
/// login may not see (another user's query without the privilege to read it) are `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerProcess {
    /// The backend's process id (PostgreSQL) or the connection id (MySQL), which Cancel and Kill take.
    pub id: i64,
    pub user: Option<String>,
    pub database: Option<String>,
    /// Where the session connects from (`10.0.0.4:51234`, `localhost`).
    pub client: Option<String>,
    /// The name the client gave itself (PostgreSQL `application_name`); MySQL has none.
    pub application: Option<String>,
    /// What the session does now: `active`, `idle`, `idle in transaction` (PostgreSQL) or the command
    /// (`Query`, `Sleep`) in MySQL.
    pub state: Option<String>,
    /// How long it has been in that state, or running its query.
    pub seconds: Option<i64>,
    /// The statement running, or the last one when idle.
    pub query: Option<String>,
}

/// The server's sessions, except the one Oxbow reads them with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessList {
    pub processes: Vec<ServerProcess>,
    /// Whether the login sees every session in full. Without the privilege (PostgreSQL
    /// `pg_read_all_stats`, MySQL `PROCESS`) other users' sessions are hidden or show no query.
    pub sees_all: bool,
}

/// A user (PostgreSQL: a role) as the server names it. MySQL accounts are `user@host`; PostgreSQL has no host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserRef {
    pub name: String,
    pub host: Option<String>,
}

/// One user of the server, with what describes it beyond its grants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerUser {
    pub name: String,
    pub host: Option<String>,
    /// Whether it can log in; PostgreSQL roles without `LOGIN` are groups. `None` where every user can.
    pub can_login: Option<bool>,
    /// What the server lets it do everywhere: `Superuser`, `Create Databases`, `Create Roles`.
    pub attributes: Vec<String>,
    /// The roles it is a member of (PostgreSQL).
    pub member_of: Vec<String>,
}

/// Where a set of privileges applies.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum GrantScope {
    /// The whole server (MySQL `*.*`).
    Global,
    /// One database (PostgreSQL `ON DATABASE`, MySQL `db.*`).
    Database { database: String },
    /// One schema of the current database (PostgreSQL).
    Schema { schema: String },
    /// One table or view: a schema's in PostgreSQL, a database's in MySQL (`schema` is the database).
    Table { schema: String, table: String },
    /// Every table and view a schema has now (PostgreSQL `ON ALL TABLES IN SCHEMA`). Only for granting and
    /// revoking: the server keeps the result as per-table grants.
    AllTables { schema: String },
    /// The privileges the tables `owner` creates later get (PostgreSQL `ALTER DEFAULT PRIVILEGES`), in
    /// `schema` or, without one, in every schema.
    DefaultTables {
        schema: Option<String>,
        owner: String,
    },
}

/// The kind of a [`GrantScope`], for saying which scopes an engine has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ScopeKind {
    Global,
    Database,
    Schema,
    Table,
    AllTables,
    DefaultTables,
}

impl GrantScope {
    pub fn kind(&self) -> ScopeKind {
        match self {
            GrantScope::Global => ScopeKind::Global,
            GrantScope::Database { .. } => ScopeKind::Database,
            GrantScope::Schema { .. } => ScopeKind::Schema,
            GrantScope::Table { .. } => ScopeKind::Table,
            GrantScope::AllTables { .. } => ScopeKind::AllTables,
            GrantScope::DefaultTables { .. } => ScopeKind::DefaultTables,
        }
    }
}

/// The privileges a user holds on one scope, in the server's names (`SELECT`, `CONNECT`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserGrant {
    pub scope: GrantScope,
    pub privileges: Vec<String>,
}

/// The privileges an engine offers on one kind of scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopePrivileges {
    pub scope: ScopeKind,
    pub privileges: Vec<String>,
}

/// What the administration forms offer on the session's engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminOptions {
    /// The encodings (PostgreSQL) or character sets (MySQL) a new database can have; the first is the usual one.
    pub encodings: Vec<String>,
    /// Whether a new database can be given an owner.
    pub database_owner: bool,
    /// Whether users are `user@host` accounts.
    pub user_hosts: bool,
    /// The scopes privileges are granted on, in the order the form lists them.
    pub scopes: Vec<ScopePrivileges>,
}

/// A database to create or drop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum DatabaseChange {
    Create {
        name: String,
        owner: Option<String>,
        encoding: Option<String>,
    },
    Drop {
        name: String,
    },
}

/// A change to a user or its privileges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UserChange {
    /// A new user that can log in. With `read_only` it can read the tables and views of the schemas the
    /// session's login sees, as the agents' read-only user does.
    Create {
        user: UserRef,
        password: String,
        read_only: bool,
    },
    SetPassword {
        user: UserRef,
        password: String,
    },
    Grant {
        user: UserRef,
        scope: GrantScope,
        privileges: Vec<String>,
    },
    Revoke {
        user: UserRef,
        scope: GrantScope,
        privileges: Vec<String>,
    },
}
