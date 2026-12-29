//! The driver traits every database engine implements, and the registry that picks one at runtime.
//!
//! Traits are small on purpose (interface segregation): a caller asks for the capability it needs, and an
//! engine without schemas can still implement the rest. Engine code lives in `drivers/<engine>/` and its
//! crate types never leave that folder.

mod backup;
mod client_certificate;
mod messages;
pub mod mysql;
mod network_failure;
pub mod postgres;
mod registry;
mod running;
mod session_zone;
mod sink;
pub mod sqlite;
pub(crate) mod timeout;

#[cfg(any(test, feature = "contract-tests"))]
pub mod contract;
#[cfg(test)]
pub(crate) mod fake;

use std::net::SocketAddr;
use std::time::Duration;

use async_trait::async_trait;

use crate::domain::{
    Cell, ColumnMeta, ConnectionConfig, DatabaseInfo, DriverError, EngineKind, LoginPrivileges,
    QuerySummary, SchemaDiagram, SchemaObjectRef, SchemaObjects, SchemaTree, StatementFailure,
    TableStructure,
};

pub use backup::{BackupSource, RestoreTarget};
pub use registry::DriverRegistry;
pub use sink::{BatchSink, SinkFlow, settle};

/// How long a socket stays idle before the OS sends the first TCP keepalive probe. Without keepalive a
/// connection whose peer vanished (Wi-Fi gone, VPN dropped, a NAT that forgot it) only fails on its next
/// use, after the OS's full retransmission timeout; with it the socket fails on its own and the next use
/// finds it closed. 30 seconds is well under the idle timeout of common NATs and load balancers.
pub(crate) const KEEPALIVE_IDLE: std::time::Duration = std::time::Duration::from_secs(30);

/// How long [`SessionContinuity::ping`] waits for the server before calling the connection lost.
pub(crate) const PING_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Opens sessions for one engine.
#[async_trait]
pub trait Connector: Send + Sync {
    fn engine(&self) -> EngineKind;

    /// `password` comes from the secret store; it is never part of `config`.
    async fn connect(
        &self,
        config: &ConnectionConfig,
        password: Option<&str>,
    ) -> Result<Box<dyn Session>, DriverError> {
        self.connect_via(config, password, None).await
    }

    /// Like [`Connector::connect`], but with `via` the socket goes to that address (the local end of an SSH
    /// tunnel) instead of `config.host:config.port`. Everything else still uses `config.host`: TLS checks
    /// the certificate against it, so `verify-full` names the real server, not 127.0.0.1.
    async fn connect_via(
        &self,
        config: &ConnectionConfig,
        password: Option<&str>,
        via: Option<SocketAddr>,
    ) -> Result<Box<dyn Session>, DriverError>;
}

/// Runs SQL and streams the results.
#[async_trait]
pub trait QueryExecutor: Send + Sync {
    /// Runs one statement. Sends the columns once, then rows in batches, in server order, and returns when
    /// the last batch was sent, or when the sink answered [`SinkFlow::Stop`]: then the statement is stopped
    /// on the server and the rest of its result is drained undecoded until the statement has ended on the
    /// wire (so a late cancel cannot hit the session's next statement), and the summary says
    /// `stopped_early`.
    ///
    /// `params` bind to the statement's placeholders in order (`$1`, `$2` in PostgreSQL, `?` in MySQL); pass
    /// `&[]` for SQL typed in the editor. Each value goes to the server as text and the server parses it as
    /// the placeholder's type, the way it would parse a literal, so a `Cell` needs no per-type encoder.
    async fn execute(
        &self,
        sql: &str,
        params: &[Cell],
        sink: &dyn BatchSink,
    ) -> Result<QuerySummary, DriverError> {
        self.execute_with_timeout(sql, params, sink, None).await
    }

    /// Like [`QueryExecutor::execute`], but the statement may run for `timeout` at most (`None`: no limit).
    /// Past it the server stops the statement (PostgreSQL `statement_timeout`; MySQL `max_execution_time`
    /// and, for the statements that variable does not cover, a `KILL QUERY` the driver sends itself) and the
    /// call fails with [`DriverError::TimedOut`], not [`DriverError::Cancelled`]: that one is only for a
    /// `cancel` somebody asked for. The limit covers this statement only; the session keeps its own setting.
    async fn execute_with_timeout(
        &self,
        sql: &str,
        params: &[Cell],
        sink: &dyn BatchSink,
        timeout: Option<Duration>,
    ) -> Result<QuerySummary, DriverError>;
}

/// Cancels the statement running on this session, on the server.
#[async_trait]
pub trait QueryCanceller: Send + Sync {
    /// Idempotent: calling it with nothing running, or twice, is `Ok(())`.
    async fn cancel(&self) -> Result<(), DriverError>;
}

/// Reads the structure shown in the sidebar.
#[async_trait]
pub trait SchemaIntrospector: Send + Sync {
    async fn schema(&self) -> Result<SchemaTree, DriverError>;

    async fn columns(&self, schema: &str, table: &str) -> Result<Vec<ColumnMeta>, DriverError>;
}

/// Reads the full structure of one table or view, for the Structure tab.
///
/// Apart from [`SchemaIntrospector`] because it is a different use: the sidebar needs a cheap listing of
/// everything, the Structure tab needs every detail of one relation (several catalog queries), and an engine
/// can offer one without the other.
#[async_trait]
pub trait TableStructureReader: Send + Sync {
    /// Columns, keys, indexes, foreign keys in both directions, constraints, triggers and DDL of
    /// `schema.table`. A relation that does not exist is a [`DriverError::Query`] with the engine's
    /// "undefined table" SQLSTATE.
    async fn table_structure(
        &self,
        schema: &str,
        table: &str,
    ) -> Result<TableStructure, DriverError>;

    /// Every table and view of `schema` with its columns, primary key and indexes, and the foreign keys
    /// declared on them, for the diagram: a few catalog queries for the whole schema, not one per table. A
    /// schema that does not exist (or that the user cannot see) is an empty diagram.
    async fn schema_diagram(&self, schema: &str) -> Result<SchemaDiagram, DriverError>;
}

/// Reads the objects of a schema besides its relations (routines, sequences, enum types, events) and the
/// definition of one of them, for the sidebar and the read-only DDL viewer.
///
/// Apart from [`SchemaIntrospector`] and per schema: the sidebar loads a schema's objects only when the
/// schema is opened, so `load_schema` stays one cheap query, and its wire shape does not change. Objects an
/// extension installed (PostgreSQL) are left out, as are system schemas, which the sidebar never lists.
#[async_trait]
pub trait SchemaObjectReader: Send + Sync {
    /// The objects of `schema`. A schema that does not exist has none.
    async fn schema_objects(&self, schema: &str) -> Result<SchemaObjects, DriverError>;

    /// SQL that recreates `object`: the server's own `CREATE` where it has one (`pg_get_functiondef`,
    /// `SHOW CREATE ...`), otherwise rebuilt from the catalog. An object that does not exist, or a kind the
    /// engine does not have, is a [`DriverError::Query`].
    async fn object_definition(
        &self,
        schema: &str,
        object: &SchemaObjectRef,
    ) -> Result<String, DriverError>;
}

/// Runs a statement that returns no rows (the `CREATE` of a routine or trigger, `BEGIN`, `DROP`) and, when the
/// server rejects it, says which line of it the server pointed at.
///
/// Apart from [`QueryExecutor`]: a failed statement there is a [`DriverError`], which every caller matches
/// on, while editing a definition needs the position the engine reports (PostgreSQL's error position,
/// MySQL's `at line N`, SQLite's error offset), which only the driver can read from its native error.
#[async_trait]
pub trait LocatedExecutor: Send + Sync {
    async fn execute_located(&self, sql: &str) -> Result<(), StatementFailure>;
}

/// Lists the databases of the server the session is connected to.
///
/// Apart from [`SchemaIntrospector`]: that one describes what is inside the current database, this one
/// describes the server. Switching is not a method here: PostgreSQL cannot change database on a connection,
/// so the session service opens a new session through the [`Connector`] for both engines.
#[async_trait]
pub trait DatabaseCatalog: Send + Sync {
    /// The databases the user can open, sorted by name, with the current one flagged. Templates and
    /// databases the user cannot connect to are left out.
    async fn list_databases(&self) -> Result<Vec<DatabaseInfo>, DriverError>;
}

/// Tells what the user the session logged in as may do, so Oxbow can warn when agents log in as one that can
/// change data.
///
/// A trait of its own: it describes the login, not the schema or a statement. An engine without logins (SQLite
/// opens a file) answers `None`.
#[async_trait]
pub trait LoginInspector: Send + Sync {
    async fn login_privileges(&self) -> Result<Option<LoginPrivileges>, DriverError>;
}

/// Tells roughly how many rows a table holds from the engine's own statistics, without reading the table,
/// so Explain can point at full scans of large tables.
///
/// A trait of its own: the estimate comes from engine-specific catalogs (PostgreSQL `pg_class`, MySQL
/// `information_schema.TABLES`), and an engine that keeps none (SQLite) answers `None`. So does a view, a
/// table that was never analyzed, and one whose statistics say zero rows, since an empty table and one
/// with no statistics yet look the same there.
#[async_trait]
pub trait RowEstimator: Send + Sync {
    async fn estimated_row_count(
        &self,
        schema: &str,
        table: &str,
    ) -> Result<Option<u64>, DriverError>;
}

/// Tells which time zone the session shows zoned timestamps in.
///
/// A trait of its own, not a method of `QueryExecutor`: the zone is session state the UI wants before any
/// statement runs (and keeps showing after `SET TIME ZONE`), not something about running SQL, and an engine
/// without zoned timestamps can answer `None` without touching the executor. It is synchronous because the
/// driver reads the zone when the session opens and refreshes it after the statements that can change it, so
/// answering is a read of cached state, never a round trip.
pub trait SessionTimeZone: Send + Sync {
    /// The zone name zoned values are rendered in (`America/Argentina/Buenos_Aires`, `UTC`, `+05:30`), or a
    /// note when the server's zone could not be used (`UTC (unrecognized session zone "X")`).
    fn time_zone(&self) -> Option<String>;
}

/// Which engine the server turned out to be, when the saved one may be wrong: MySQL and MariaDB share a
/// driver and a port, so a connection saved as one can be the other.
pub trait ServerIdentity: Send + Sync {
    /// The engine the server identified itself as, read when the session opened; `None` when the driver
    /// has nothing to add to the saved engine.
    fn detected_engine(&self) -> Option<EngineKind> {
        None
    }
}

/// The state of a session that a replacement connection must carry over after the old one was lost.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionSnapshot {
    /// The database the session is in now (MySQL's `USE` can move it away from the one it opened in).
    pub database: Option<String>,
    /// The session's time zone setting as the server reports it (`Europe/Paris`, `+05:30`, `SYSTEM`), to
    /// set again on the new connection.
    pub time_zone: Option<String>,
    /// Whether a transaction may be open. A lost connection rolls it back, and the user must hear that
    /// before a later statement runs outside it. A driver that cannot tell for sure answers `true` when in
    /// doubt.
    pub in_transaction: bool,
    /// A statement failed inside the open transaction and the engine aborted it: every statement but a
    /// rollback fails until it ends, and `COMMIT` rolls it back (PostgreSQL). Engines where a failed
    /// statement leaves the transaction usable always answer `false`.
    pub transaction_failed: bool,
}

/// What the session service needs to notice a dead connection and replace it.
///
/// A trait of its own: it is about the connection's health and state, not about running SQL or reading the
/// schema, and the service is its only caller.
#[async_trait]
pub trait SessionContinuity: Send + Sync {
    /// A cheap round trip that fails with [`DriverError::ConnectionLost`] when the connection is gone. Only
    /// called while no statement runs on the session.
    async fn ping(&self) -> Result<(), DriverError>;

    /// Whether the driver already knows, without a round trip, that the connection is closed (the server
    /// ended it). `false` means "not known", not "alive".
    fn is_known_closed(&self) -> bool {
        false
    }

    /// The state to carry over, from cached values: never a round trip, the connection may be dead.
    fn snapshot(&self) -> SessionSnapshot;

    /// Applies `snapshot` to this freshly opened session, except the database (the connector already
    /// opened the new session in it) and the transaction (it is gone).
    async fn restore(&self, snapshot: &SessionSnapshot) -> Result<(), DriverError>;
}

/// An open connection with everything the app needs from it.
pub trait Session:
    QueryExecutor
    + QueryCanceller
    + SchemaIntrospector
    + TableStructureReader
    + SchemaObjectReader
    + LocatedExecutor
    + DatabaseCatalog
    + LoginInspector
    + RowEstimator
    + SessionTimeZone
    + ServerIdentity
    + SessionContinuity
    + BackupSource
    + RestoreTarget
{
}

impl<
    T: QueryExecutor
        + QueryCanceller
        + SchemaIntrospector
        + TableStructureReader
        + SchemaObjectReader
        + LocatedExecutor
        + DatabaseCatalog
        + LoginInspector
        + RowEstimator
        + SessionTimeZone
        + ServerIdentity
        + SessionContinuity
        + BackupSource
        + RestoreTarget,
> Session for T
{
}
