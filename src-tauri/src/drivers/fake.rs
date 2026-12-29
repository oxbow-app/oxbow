//! An in-memory driver for tests. It proves the traits are usable and runs the contract checks without
//! a database.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use crate::domain::{
    Cell, ColumnMeta, ConnectionConfig, DatabaseInfo, DiagramTable, DriverError, EngineKind,
    LoginPrivileges, PrimaryKey, QuerySummary, RoutineInfo, RoutineKind, Row, SchemaDiagram,
    SchemaNode, SchemaObjectKind, SchemaObjectRef, SchemaObjects, SchemaTree, ServerMessage,
    StatementFailure, StructureColumn, TableKind, TableNode, TableStructure, UnreachableReason,
};

use super::{
    BatchSink, Connector, DatabaseCatalog, LocatedExecutor, LoginInspector, QueryCanceller,
    QueryExecutor, RowEstimator, SchemaIntrospector, SchemaObjectReader, Session,
    SessionContinuity, SessionSnapshot, SessionTimeZone, SinkFlow, TableStructureReader, settle,
};

pub struct FakeConnector {
    engine: EngineKind,
    server: Arc<FakeServer>,
}

impl FakeConnector {
    pub fn new(engine: EngineKind) -> Self {
        Self {
            engine,
            server: Arc::default(),
        }
    }

    /// The server the connector's sessions talk to, for tests that drop connections.
    pub fn server(&self) -> Arc<FakeServer> {
        Arc::clone(&self.server)
    }
}

/// The pretend server behind a [`FakeConnector`]: it can drop every open connection, refuse new ones, and
/// drop the connection in the middle of a given statement, like a `pg_terminate_backend` or a `KILL`.
#[derive(Default)]
pub struct FakeServer {
    /// Bumped by every kill; a session opened in an older epoch has lost its connection.
    epoch: AtomicU64,
    refusing: AtomicBool,
    connects: AtomicU32,
    /// One-shot losses: `(pattern, after_columns)`.
    losses: Mutex<Vec<(String, bool)>>,
}

impl FakeServer {
    /// Drops every open connection: their next use fails with `ConnectionLost`.
    pub fn kill_connections(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
    }

    /// While `refuse` is set, connecting fails as if the server were down.
    pub fn refuse_connections(&self, refuse: bool) {
        self.refusing.store(refuse, Ordering::SeqCst);
    }

    /// How many connections were opened so far.
    pub fn connects(&self) -> u32 {
        self.connects.load(Ordering::SeqCst)
    }

    /// The next statement containing `pattern` loses the connection while it runs: before sending anything,
    /// or after sending its columns when `after_columns` is set. Only once.
    pub fn lose_on(&self, pattern: &str, after_columns: bool) {
        self.losses
            .lock()
            .expect("loss list lock is never poisoned")
            .push((pattern.to_owned(), after_columns));
    }

    /// Takes the loss planned for `sql`, if any: `Some(after_columns)`.
    fn take_loss(&self, sql: &str) -> Option<bool> {
        let mut losses = self
            .losses
            .lock()
            .expect("loss list lock is never poisoned");
        let index = losses
            .iter()
            .position(|(pattern, _)| sql.contains(pattern.as_str()))?;
        Some(losses.remove(index).1)
    }
}

fn lost() -> DriverError {
    DriverError::ConnectionLost {
        message: "terminated by the fake server".into(),
    }
}

#[async_trait]
impl Connector for FakeConnector {
    fn engine(&self) -> EngineKind {
        self.engine
    }

    async fn connect_via(
        &self,
        config: &ConnectionConfig,
        password: Option<&str>,
        _via: Option<std::net::SocketAddr>,
    ) -> Result<Box<dyn Session>, DriverError> {
        if password == Some("wrong") {
            return Err(DriverError::AuthenticationFailed {
                message: "password rejected".into(),
            });
        }
        if self.server.refusing.load(Ordering::SeqCst) {
            return Err(DriverError::Unreachable {
                message: "connection refused".into(),
                reason: UnreachableReason::Refused,
            });
        }
        if config.database.as_deref() == Some("missing") {
            return Err(DriverError::DatabaseNotFound {
                message: "database \"missing\" does not exist".into(),
            });
        }
        self.server.connects.fetch_add(1, Ordering::SeqCst);
        let mut session = FakeSession::with_rows(5, 2);
        session.database = config.database.clone();
        session.link = Some((
            Arc::clone(&self.server),
            self.server.epoch.load(Ordering::SeqCst),
        ));
        Ok(Box::new(session))
    }
}

/// Answers every query with `row_count` rows of `(id int, name text)`, in batches of `batch_size`. Like a
/// server, it yields between batches and a cancel only stops a statement that is running.
///
/// Like a server, `BEGIN`, `COMMIT` and `ROLLBACK` return nothing, and `UPDATE`, `INSERT` and `DELETE`
/// return no rows and report one affected row (a successful single-row edit). [`FakeSession::affecting`]
/// and [`FakeSession::failing_on`] override that for statements containing a given text. Every statement
/// is recorded, in order, for [`FakeSession::executed`].
pub struct FakeSession {
    row_count: i64,
    batch_size: usize,
    running: AtomicBool,
    cancelled: AtomicBool,
    cancel_calls: Mutex<u32>,
    rules: Vec<(String, FakeOutcome)>,
    executed: Mutex<Vec<String>>,
    /// The timeout each statement was run with, in order.
    timeouts: Mutex<Vec<Option<std::time::Duration>>>,
    database: Option<String>,
    /// The server and the epoch the session connected in; `None` for a session built directly.
    link: Option<(Arc<FakeServer>, u64)>,
    /// Set by `SET TIME ZONE x` and by `restore`.
    time_zone: Mutex<Option<String>>,
    /// Set by `BEGIN`, cleared by `COMMIT` and `ROLLBACK`.
    in_transaction: AtomicBool,
}

/// What a statement matching a rule does instead of the default.
enum FakeOutcome {
    Affects(u64),
    Says(ServerMessage),
    Fails(DriverError),
}

impl FakeSession {
    pub fn with_rows(row_count: i64, batch_size: usize) -> Self {
        Self {
            row_count,
            batch_size,
            running: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
            cancel_calls: Mutex::new(0),
            rules: Vec::new(),
            executed: Mutex::new(Vec::new()),
            timeouts: Mutex::new(Vec::new()),
            database: None,
            link: None,
            time_zone: Mutex::new(None),
            in_transaction: AtomicBool::new(false),
        }
    }

    /// Statements containing `pattern` succeed and report `message` as a server message.
    pub fn saying(mut self, pattern: &str, message: ServerMessage) -> Self {
        self.rules
            .push((pattern.to_owned(), FakeOutcome::Says(message)));
        self
    }

    /// Statements containing `pattern` report `rows_affected` rows. The first matching rule wins.
    pub fn affecting(mut self, pattern: &str, rows_affected: u64) -> Self {
        self.rules
            .push((pattern.to_owned(), FakeOutcome::Affects(rows_affected)));
        self
    }

    /// Statements containing `pattern` fail with a query error, as a constraint violation would.
    pub fn failing_on(mut self, pattern: &str) -> Self {
        let error = DriverError::Query {
            message: format!("statement containing {pattern:?} failed"),
            code: Some("23505".into()),
        };
        self.rules
            .push((pattern.to_owned(), FakeOutcome::Fails(error)));
        self
    }

    /// The SQL of every statement executed so far, in order.
    pub fn executed(&self) -> Vec<String> {
        self.executed
            .lock()
            .expect("statement log lock is never poisoned")
            .clone()
    }

    /// The timeout of every statement executed so far, in order.
    pub fn timeouts(&self) -> Vec<Option<std::time::Duration>> {
        self.timeouts
            .lock()
            .expect("timeout log lock is never poisoned")
            .clone()
    }

    /// Fails once the fake server dropped this session's connection.
    fn check_alive(&self) -> Result<(), DriverError> {
        match &self.link {
            Some((server, epoch)) if server.epoch.load(Ordering::SeqCst) != *epoch => Err(lost()),
            _ => Ok(()),
        }
    }

    /// Follows `BEGIN`, `COMMIT`, `ROLLBACK` (not `ROLLBACK TO` a savepoint) and `SET TIME ZONE` like a server
    /// would.
    fn track_state(&self, sql: &str) {
        let upper = sql.trim().to_ascii_uppercase();
        if upper.starts_with("BEGIN") {
            self.in_transaction.store(true, Ordering::SeqCst);
        } else if upper.starts_with("COMMIT")
            || (upper.starts_with("ROLLBACK") && !upper.starts_with("ROLLBACK TO"))
        {
            self.in_transaction.store(false, Ordering::SeqCst);
        } else if upper.starts_with("SET TIME ZONE ") {
            let zone = sql.trim()["SET TIME ZONE ".len()..].trim_matches(['\'', ' ']);
            *self.time_zone.lock().expect("zone lock is never poisoned") = Some(zone.to_owned());
        }
    }

    /// The result of a statement that returns no rows, or `None` for one that streams rows.
    fn command_outcome(&self, sql: &str) -> Option<Result<QuerySummary, DriverError>> {
        let summary_with = |rows_affected, messages| QuerySummary {
            rows_returned: 0,
            rows_affected,
            elapsed_ms: 0,
            time_zone: None,
            stopped_early: false,
            messages,
        };
        let summary = |rows_affected| summary_with(rows_affected, Vec::new());
        if let Some((_, outcome)) = self.rules.iter().find(|(pattern, _)| sql.contains(pattern)) {
            return Some(match outcome {
                FakeOutcome::Affects(rows) => Ok(summary(Some(*rows))),
                FakeOutcome::Says(message) => Ok(summary_with(None, vec![message.clone()])),
                FakeOutcome::Fails(error) => Err(error.clone()),
            });
        }
        let keyword = sql.split_whitespace().next()?.to_ascii_uppercase();
        match keyword.as_str() {
            "BEGIN" | "COMMIT" | "ROLLBACK" => Some(Ok(summary(None))),
            "UPDATE" | "INSERT" | "DELETE" => Some(Ok(summary(Some(1)))),
            _ => None,
        }
    }

    fn columns() -> Vec<ColumnMeta> {
        vec![
            ColumnMeta {
                name: "id".into(),
                type_name: "int8".into(),
                nullable: Some(false),
                is_primary_key: true,
                source: None,
            },
            ColumnMeta {
                name: "name".into(),
                type_name: "text".into(),
                nullable: Some(true),
                is_primary_key: false,
                source: None,
            },
        ]
    }
}

#[async_trait]
impl QueryExecutor for FakeSession {
    async fn execute_with_timeout(
        &self,
        sql: &str,
        _params: &[Cell],
        sink: &dyn BatchSink,
        timeout: Option<std::time::Duration>,
    ) -> Result<QuerySummary, DriverError> {
        self.timeouts
            .lock()
            .expect("timeout log lock is never poisoned")
            .push(timeout);
        if sql.trim().is_empty() {
            return Err(DriverError::Query {
                message: "empty statement".into(),
                code: None,
            });
        }
        self.check_alive()?;
        self.executed
            .lock()
            .expect("statement log lock is never poisoned")
            .push(sql.to_owned());
        if let Some((server, _)) = &self.link
            && let Some(after_columns) = server.take_loss(sql)
        {
            if after_columns {
                sink.columns(Self::columns())?;
            }
            server.kill_connections();
            return Err(lost());
        }
        self.track_state(sql);
        if let Some(outcome) = self.command_outcome(sql) {
            return outcome;
        }
        if sql.starts_with("SELECT COUNT(*)") {
            return Self::count(self.row_count, sink);
        }
        self.cancelled.store(false, Ordering::SeqCst);
        self.running.store(true, Ordering::SeqCst);
        let result = self.stream(sink).await;
        self.running.store(false, Ordering::SeqCst);
        result
    }
}

impl FakeSession {
    /// What a server answers to `SELECT COUNT(*) ...`: one `int8` column and one row holding `rows`.
    fn count(rows: i64, sink: &dyn BatchSink) -> Result<QuerySummary, DriverError> {
        sink.columns(vec![ColumnMeta {
            name: "count".into(),
            type_name: "int8".into(),
            nullable: None,
            is_primary_key: false,
            source: None,
        }])?;
        sink.rows(vec![vec![Cell::Int(rows)]])?;
        Ok(QuerySummary {
            rows_returned: 1,
            rows_affected: None,
            elapsed_ms: 0,
            time_zone: None,
            stopped_early: false,
            messages: Vec::new(),
        })
    }

    async fn stream(&self, sink: &dyn BatchSink) -> Result<QuerySummary, DriverError> {
        sink.columns(Self::columns())?;
        let rows: Vec<Row> = (1..=self.row_count)
            .map(|id| vec![Cell::Int(id), Cell::Text(format!("row {id}"))])
            .collect();
        let mut sent: u64 = 0;
        let mut stopped_early = false;
        for batch in rows.chunks(self.batch_size) {
            if self.cancelled.load(Ordering::SeqCst) {
                return Err(DriverError::Cancelled);
            }
            let flow = settle(sink, sink.rows(batch.to_vec())?).await;
            sent += batch.len() as u64;
            if flow == SinkFlow::Stop {
                // Like a real driver: stop yielding rows; the rest is discarded.
                stopped_early = sent < rows.len() as u64;
                break;
            }
            tokio::task::yield_now().await;
        }
        Ok(QuerySummary {
            rows_returned: sent,
            rows_affected: None,
            elapsed_ms: 0,
            time_zone: None,
            stopped_early,
            messages: Vec::new(),
        })
    }
}

#[async_trait]
impl RowEstimator for FakeSession {
    /// The fake's statistics are exact: every table holds `row_count` rows.
    async fn estimated_row_count(
        &self,
        _schema: &str,
        _table: &str,
    ) -> Result<Option<u64>, DriverError> {
        self.check_alive()?;
        Ok(u64::try_from(self.row_count).ok().filter(|rows| *rows > 0))
    }
}

#[async_trait]
impl LoginInspector for FakeSession {
    async fn login_privileges(&self) -> Result<Option<LoginPrivileges>, DriverError> {
        self.check_alive()?;
        Ok(Some(LoginPrivileges {
            user: "fake".to_owned(),
            writes_rows: Some(true),
            changes_tables: Some(false),
        }))
    }
}

#[async_trait]
impl DatabaseCatalog for FakeSession {
    async fn list_databases(&self) -> Result<Vec<DatabaseInfo>, DriverError> {
        self.check_alive()?;
        let current = self.database.as_deref().unwrap_or("app");
        Ok(["app", "other"]
            .into_iter()
            .map(|name| DatabaseInfo {
                name: name.to_owned(),
                is_system: false,
                is_current: name == current,
            })
            .collect())
    }
}

/// The fake has one table, `people`, whose rows `execute` answers for any `SELECT`.
#[async_trait]
impl crate::drivers::BackupSource for FakeSession {
    async fn begin_backup(&self) -> Result<(), DriverError> {
        self.check_alive()
    }

    async fn backup_plan(
        &self,
        _scope: &crate::domain::BackupScope,
    ) -> Result<crate::domain::BackupPlan, DriverError> {
        self.check_alive()?;
        Ok(crate::domain::BackupPlan {
            server: "Fake 1.0".to_owned(),
            database: self.database.clone().unwrap_or_else(|| "app".to_owned()),
            before_data: vec![crate::domain::BackupStatement::plain(
                "CREATE TABLE people (id int, name text)",
            )],
            tables: vec![crate::domain::BackupTable {
                name: "people".to_owned(),
                select: "SELECT id, name FROM people".to_owned(),
                insert: "INSERT INTO people (id, name) VALUES".to_owned(),
            }],
            ..crate::domain::BackupPlan::default()
        })
    }

    async fn end_backup(&self) -> Result<(), DriverError> {
        Ok(())
    }
}

#[async_trait]
impl crate::drivers::RestoreTarget for FakeSession {
    async fn create_database(&self, _name: &str) -> Result<(), DriverError> {
        self.check_alive()
    }

    async fn relation_count(&self) -> Result<u64, DriverError> {
        self.check_alive()?;
        Ok(0)
    }

    fn restores_atomically(&self) -> bool {
        true
    }

    async fn begin_restore(&self) -> Result<(), DriverError> {
        self.check_alive()
    }

    async fn finish_restore(&self, _keep: bool) -> Result<(), DriverError> {
        Ok(())
    }
}

impl crate::drivers::ServerIdentity for FakeSession {}

impl SessionTimeZone for FakeSession {
    fn time_zone(&self) -> Option<String> {
        self.time_zone
            .lock()
            .expect("zone lock is never poisoned")
            .clone()
    }
}

#[async_trait]
impl SessionContinuity for FakeSession {
    async fn ping(&self) -> Result<(), DriverError> {
        self.check_alive()
    }

    fn snapshot(&self) -> SessionSnapshot {
        SessionSnapshot {
            database: self.database.clone(),
            time_zone: self.time_zone(),
            in_transaction: self.in_transaction.load(Ordering::SeqCst),
            transaction_failed: false,
        }
    }

    async fn restore(&self, snapshot: &SessionSnapshot) -> Result<(), DriverError> {
        self.check_alive()?;
        *self.time_zone.lock().expect("zone lock is never poisoned") = snapshot.time_zone.clone();
        Ok(())
    }
}

#[async_trait]
impl QueryCanceller for FakeSession {
    async fn cancel(&self) -> Result<(), DriverError> {
        if self.running.load(Ordering::SeqCst) {
            self.cancelled.store(true, Ordering::SeqCst);
        }
        *self
            .cancel_calls
            .lock()
            .expect("cancel counter lock is never poisoned") += 1;
        Ok(())
    }
}

#[async_trait]
impl SchemaIntrospector for FakeSession {
    async fn schema(&self) -> Result<SchemaTree, DriverError> {
        self.check_alive()?;
        Ok(SchemaTree {
            schemas: vec![SchemaNode {
                name: "public".into(),
                tables: vec![TableNode {
                    name: "items".into(),
                    kind: TableKind::Table,
                }],
            }],
        })
    }

    async fn columns(&self, schema: &str, table: &str) -> Result<Vec<ColumnMeta>, DriverError> {
        self.check_alive()?;
        let Some(_) = (schema == "public" && table == "items").then_some(()) else {
            return Err(DriverError::Query {
                message: format!("{schema}.{table} does not exist"),
                code: None,
            });
        };
        Ok(Self::columns())
    }
}

#[async_trait]
impl TableStructureReader for FakeSession {
    async fn table_structure(
        &self,
        schema: &str,
        table: &str,
    ) -> Result<TableStructure, DriverError> {
        let columns = self.columns(schema, table).await?;
        Ok(TableStructure {
            schema: schema.to_owned(),
            name: table.to_owned(),
            kind: TableKind::Table,
            comment: None,
            columns: columns
                .into_iter()
                .map(|column| StructureColumn {
                    name: column.name,
                    data_type: column.type_name,
                    nullable: column.nullable.unwrap_or(true),
                    default: None,
                    comment: None,
                    identity: None,
                    generated: None,
                    on_update: None,
                    collation: None,
                    is_primary_key: column.is_primary_key,
                })
                .collect(),
            primary_key: Some(PrimaryKey {
                name: "items_pkey".into(),
                columns: vec!["id".into()],
            }),
            indexes: Vec::new(),
            foreign_keys: Vec::new(),
            referenced_by: Vec::new(),
            checks: Vec::new(),
            uniques: Vec::new(),
            triggers: Vec::new(),
            view_definition: None,
            ddl: "CREATE TABLE public.items (id int8 PRIMARY KEY, name text);".into(),
        })
    }

    /// The one fake table, with its columns and key.
    async fn schema_diagram(&self, schema: &str) -> Result<SchemaDiagram, DriverError> {
        let items = self.table_structure(schema, "items").await?;
        Ok(SchemaDiagram {
            schema: schema.to_owned(),
            tables: vec![DiagramTable {
                name: items.name,
                kind: items.kind,
                comment: items.comment,
                columns: items.columns,
                primary_key: items.primary_key,
                indexes: items.indexes,
            }],
            foreign_keys: Vec::new(),
        })
    }
}

/// Records the statement like `execute`; a statement a `failing_on` rule matches fails on its first line.
#[async_trait]
impl LocatedExecutor for FakeSession {
    async fn execute_located(&self, sql: &str) -> Result<(), StatementFailure> {
        self.check_alive()?;
        self.executed
            .lock()
            .expect("statement log lock is never poisoned")
            .push(sql.to_owned());
        self.track_state(sql);
        match self.command_outcome(sql) {
            Some(Err(error)) => Err(StatementFailure {
                error,
                line: Some(1),
            }),
            _ => Ok(()),
        }
    }
}

/// `public` has one function, `add_one(integer)`; every other schema is empty.
#[async_trait]
impl SchemaObjectReader for FakeSession {
    async fn schema_objects(&self, schema: &str) -> Result<SchemaObjects, DriverError> {
        if schema != "public" {
            return Ok(SchemaObjects::default());
        }
        Ok(SchemaObjects {
            routines: vec![RoutineInfo {
                name: "add_one".into(),
                kind: RoutineKind::Function,
                arguments: "n integer".into(),
                signature: "integer".into(),
                return_type: Some("integer".into()),
                language: "sql".into(),
            }],
            ..SchemaObjects::default()
        })
    }

    async fn object_definition(
        &self,
        schema: &str,
        object: &SchemaObjectRef,
    ) -> Result<String, DriverError> {
        if schema == "public"
            && object.kind == SchemaObjectKind::Function
            && object.name == "add_one"
        {
            return Ok(
                "CREATE FUNCTION public.add_one(n integer) RETURNS integer AS 'select n + 1';"
                    .into(),
            );
        }
        Err(DriverError::Query {
            message: format!("{schema}.{} does not exist", object.name),
            code: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::FakeSession;
    use crate::drivers::contract;

    #[tokio::test]
    async fn satisfies_the_driver_contract() {
        let session = FakeSession::with_rows(5, 2);

        contract::assert_session_contract(
            &session,
            "select * from items",
            5,
            "select * from items",
        )
        .await;
    }
}
