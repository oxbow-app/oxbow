//! Importing a file's rows into a table, all or nothing.
//!
//! Every row goes in one transaction, in multi-row `INSERT`s of up to `MAX_ROWS_PER_INSERT` rows, each
//! behind a savepoint. When one fails, the rows of that `INSERT` are tried one by one to find the row at
//! fault, and then everything is rolled back. A new table is created first: inside the transaction where
//! the engine allows it, and otherwise dropped again if the import fails.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;

use crate::ddl::{ColumnDef, DdlError, SchemaChange, build_schema_changes};
use crate::dialects::engine_dialect;
use crate::domain::{Cell, ColumnMeta, DriverError, EngineKind, Row};
use crate::drivers::{BatchSink, Session, SinkFlow};
use crate::edits::TableRef;
use crate::import::{
    ImportDialect, ImportError, ImportTarget, RowReader, insert_rows, rows_per_insert,
};

const SAVEPOINT: &str = "oxbow_import";

/// Why an import did not happen. In every case no row was kept, and a table created for it is gone.
#[derive(Debug, thiserror::Error)]
pub enum ImportServiceError {
    /// The file could not be read, at the start or at some row.
    #[error(transparent)]
    File(#[from] ImportError),
    /// The target table's columns could not be read, or the server failed outside any row.
    #[error(transparent)]
    Driver(#[from] DriverError),
    /// A mapping names a file column the file does not have (it changed since the preview).
    #[error("the file has no column {name}")]
    UnknownSourceColumn { name: String },
    /// A mapping names a column the table does not have.
    #[error("the table has no column {name}")]
    UnknownTargetColumn { name: String },
    /// No column is mapped, so there is nothing to insert.
    #[error("no column is imported")]
    NothingToImport,
    /// The new table could not be turned into `CREATE TABLE` (an empty name, an invalid type).
    #[error("the new table is invalid: {source}")]
    InvalidNewTable {
        #[source]
        source: DdlError,
    },
    /// The server refused to create the new table.
    #[error("the table could not be created: {source}")]
    CreateTableFailed {
        #[source]
        source: DriverError,
    },
    /// The server rejected row `row` of the file (from 1, header not counted).
    #[error("row {row} failed: {source}")]
    RowFailed {
        row: u64,
        #[source]
        source: DriverError,
    },
    /// The user stopped the import.
    #[error("the import was stopped")]
    Cancelled,
    /// `BEGIN` or `COMMIT` failed.
    #[error("the transaction failed: {source}")]
    Transaction {
        #[source]
        source: DriverError,
    },
}

/// What a finished import reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub rows_imported: u64,
    /// The import created the table.
    pub created_table: bool,
}

/// The stop flag of each running import, by session. A session runs one import at a time (it holds the
/// session exclusively), so the session id names the import.
#[derive(Default)]
pub struct RunningImports {
    flags: Mutex<HashMap<String, Arc<ImportFlags>>>,
}

/// Holds an import's place in [`RunningImports`]; dropping it, when the import ends, removes it.
pub struct RunningImport<'a> {
    imports: &'a RunningImports,
    session_id: String,
    flags: Arc<ImportFlags>,
}

#[derive(Default)]
struct ImportFlags {
    cancelled: AtomicBool,
    /// The import holds the session, so the statement running on it is the import's.
    holding: AtomicBool,
}

impl RunningImports {
    pub fn start(&self, session_id: &str) -> RunningImport<'_> {
        let flags = Arc::new(ImportFlags::default());
        self.lock()
            .insert(session_id.to_owned(), Arc::clone(&flags));
        RunningImport {
            imports: self,
            session_id: session_id.to_owned(),
            flags,
        }
    }

    /// Asks the session's import to stop before its next statement. `true` when the import already holds
    /// the session, so cancelling the statement running on it stops the import sooner; `false` when none
    /// is running or it still waits for the session (cancelling then would hit somebody else's statement).
    pub fn stop(&self, session_id: &str) -> bool {
        let Some(flags) = self.lock().get(session_id).cloned() else {
            return false;
        };
        flags.cancelled.store(true, Ordering::SeqCst);
        flags.holding.load(Ordering::SeqCst)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<ImportFlags>>> {
        // A panic while holding the lock leaves only a map of flags behind, still usable.
        self.flags
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl RunningImport<'_> {
    /// The flag `import_rows` checks; set by [`RunningImports::stop`].
    pub fn cancelled(&self) -> &AtomicBool {
        &self.flags.cancelled
    }

    /// Marks the session as held by this import (see [`RunningImports::stop`]).
    pub fn holding(&self) {
        self.flags.holding.store(true, Ordering::SeqCst);
    }
}

impl Drop for RunningImport<'_> {
    fn drop(&mut self) {
        let mut flags = self.imports.lock();
        if flags
            .get(&self.session_id)
            .is_some_and(|flags| Arc::ptr_eq(flags, &self.flags))
        {
            flags.remove(&self.session_id);
        }
    }
}

/// How the file's rows become the table's: which file column feeds each table column, and the SQL
/// around the inserts.
struct Plan {
    table: TableRef,
    /// The table columns, in insert order.
    columns: Vec<String>,
    /// For each table column, the index of its file column.
    sources: Vec<usize>,
    /// For each table column, whether `true`/`false` text goes as a boolean.
    booleans: Vec<bool>,
    create: Option<String>,
    drop: Option<String>,
}

/// Imports every row `reader` gives into `target`, calling `progress` with the rows inserted so far after
/// each `INSERT`. `cancelled` is checked before each one; `cancel` on the session stops the one running.
/// The caller must hold the session exclusively (see `SessionPool::exclusive`).
pub async fn import_rows(
    session: &dyn Session,
    engine: EngineKind,
    reader: Box<dyn RowReader>,
    target: &ImportTarget,
    cancelled: &AtomicBool,
    progress: &(dyn Fn(u64) + Sync),
) -> Result<ImportSummary, ImportServiceError> {
    if cancelled.load(Ordering::SeqCst) {
        return Err(ImportServiceError::Cancelled);
    }
    let dialect = engine_dialect(engine).import;
    let plan = plan(session, engine, dialect, reader.columns(), target).await?;
    let created_table = plan.create.is_some();
    let ddl_in_transaction = dialect.transactional_ddl();

    if let Some(create) = plan.create.as_deref().filter(|_| !ddl_in_transaction) {
        run(session, create)
            .await
            .map_err(|source| ImportServiceError::CreateTableFailed { source })?;
    }
    if let Err(source) = run(session, "BEGIN").await {
        drop_created(session, &plan, ddl_in_transaction).await;
        return Err(ImportServiceError::Transaction { source });
    }

    let outcome = insert_all(
        session,
        engine,
        &plan,
        reader,
        ddl_in_transaction,
        cancelled,
        progress,
    )
    .await;
    let rows_imported = match outcome {
        Ok(rows) => rows,
        Err(error) => {
            rollback(session).await;
            drop_created(session, &plan, ddl_in_transaction).await;
            return Err(error);
        }
    };
    if let Err(source) = run(session, "COMMIT").await {
        rollback(session).await;
        drop_created(session, &plan, ddl_in_transaction).await;
        return Err(ImportServiceError::Transaction { source });
    }
    Ok(ImportSummary {
        rows_imported,
        created_table,
    })
}

/// Inside the transaction: the `CREATE TABLE` when it belongs there, then the rows in batches.
async fn insert_all(
    session: &dyn Session,
    engine: EngineKind,
    plan: &Plan,
    mut reader: Box<dyn RowReader>,
    ddl_in_transaction: bool,
    cancelled: &AtomicBool,
    progress: &(dyn Fn(u64) + Sync),
) -> Result<u64, ImportServiceError> {
    if let Some(create) = plan.create.as_deref().filter(|_| ddl_in_transaction) {
        run(session, create)
            .await
            .map_err(|source| ImportServiceError::CreateTableFailed { source })?;
    }
    let batch_size = rows_per_insert(plan.columns.len());
    let mut rows_read = 0;
    loop {
        if cancelled.load(Ordering::SeqCst) {
            return Err(ImportServiceError::Cancelled);
        }
        let (returned, batch) = read_batch(reader, batch_size).await;
        reader = returned;
        let batch = batch?;
        if batch.is_empty() {
            return Ok(rows_read);
        }
        let rows: Vec<Vec<Cell>> = batch.iter().map(|row| plan.row(row)).collect();
        insert_batch(session, engine, plan, &rows, rows_read + 1).await?;
        rows_read += rows.len() as u64;
        progress(rows_read);
    }
}

/// One `INSERT` of `rows` behind a savepoint; if it fails, the row at fault. `first_row` is the file row
/// number of `rows[0]`.
async fn insert_batch(
    session: &dyn Session,
    engine: EngineKind,
    plan: &Plan,
    rows: &[Vec<Cell>],
    first_row: u64,
) -> Result<(), ImportServiceError> {
    run(session, &format!("SAVEPOINT {SAVEPOINT}")).await?;
    let statement = insert_rows(engine, &plan.table, &plan.columns, rows);
    let error = match execute(session, &statement.sql, &statement.params).await {
        Ok(()) => {
            run(session, &format!("RELEASE SAVEPOINT {SAVEPOINT}")).await?;
            return Ok(());
        }
        Err(DriverError::Cancelled) => return Err(ImportServiceError::Cancelled),
        Err(error) => error,
    };
    if rows.len() == 1 {
        return Err(ImportServiceError::RowFailed {
            row: first_row,
            source: error,
        });
    }
    // In PostgreSQL the failed statement aborted the transaction; back to the savepoint, it can go on.
    run(session, &format!("ROLLBACK TO SAVEPOINT {SAVEPOINT}")).await?;
    for (offset, row) in rows.iter().enumerate() {
        let single = insert_rows(
            engine,
            &plan.table,
            &plan.columns,
            std::slice::from_ref(row),
        );
        match execute(session, &single.sql, &single.params).await {
            Ok(()) => {}
            Err(DriverError::Cancelled) => return Err(ImportServiceError::Cancelled),
            Err(source) => {
                return Err(ImportServiceError::RowFailed {
                    row: first_row + offset as u64,
                    source,
                });
            }
        }
    }
    // Every row went in alone; the batch failed on something they share. The first row stands for it.
    Err(ImportServiceError::RowFailed {
        row: first_row,
        source: error,
    })
}

/// Up to `size` rows, read on the blocking pool: readers do file I/O. The reader comes back with them.
async fn read_batch(
    mut reader: Box<dyn RowReader>,
    size: usize,
) -> (
    Box<dyn RowReader>,
    Result<Vec<Vec<Cell>>, ImportServiceError>,
) {
    let joined = tokio::task::spawn_blocking(move || {
        let mut rows = Vec::with_capacity(size);
        let outcome = loop {
            if rows.len() == size {
                break Ok(rows);
            }
            match reader.next_row() {
                Ok(Some(row)) => rows.push(row),
                Ok(None) => break Ok(rows),
                Err(error) => break Err(error),
            }
        };
        (reader, outcome)
    })
    .await;
    match joined {
        Ok((reader, outcome)) => (reader, outcome.map_err(ImportServiceError::from)),
        Err(error) => {
            // The reader panicked or the runtime is shutting down; the reader is gone with the task.
            log::error!("reading the import file failed: {error}");
            (
                Box::new(Exhausted),
                Err(ImportError::FileUnreadable {
                    message: error.to_string(),
                }
                .into()),
            )
        }
    }
}

/// Stands in for a reader lost with a failed task; the import stops before asking it for rows.
struct Exhausted;

impl RowReader for Exhausted {
    fn columns(&self) -> &[String] {
        &[]
    }

    fn next_row(&mut self) -> Result<Option<Vec<Cell>>, ImportError> {
        Ok(None)
    }
}

/// Checks `target` against the file and the table, and builds the SQL around the inserts.
async fn plan(
    session: &dyn Session,
    engine: EngineKind,
    dialect: &dyn ImportDialect,
    file_columns: &[String],
    target: &ImportTarget,
) -> Result<Plan, ImportServiceError> {
    let source_index = |name: &str| {
        file_columns
            .iter()
            .position(|column| column == name)
            .ok_or_else(|| ImportServiceError::UnknownSourceColumn {
                name: name.to_owned(),
            })
    };
    let table = TableRef {
        schema: Some(target.schema().to_owned()),
        table: target.table().to_owned(),
    };
    match target {
        ImportTarget::ExistingTable {
            schema,
            table: name,
            columns,
        } => {
            if columns.is_empty() {
                return Err(ImportServiceError::NothingToImport);
            }
            let table_columns = session.columns(schema, name).await?;
            let mut plan = Plan::empty(table);
            for mapping in columns {
                let meta = find_column(&table_columns, &mapping.target)?;
                plan.columns.push(meta.name.clone());
                plan.sources.push(source_index(&mapping.source)?);
                plan.booleans
                    .push(dialect.needs_boolean_values(&meta.type_name));
            }
            Ok(plan)
        }
        ImportTarget::NewTable {
            schema,
            table: name,
            columns,
            primary_key,
        } => {
            if columns.is_empty() {
                return Err(ImportServiceError::NothingToImport);
            }
            let mut plan = Plan::empty(table);
            for column in columns {
                plan.columns.push(column.name.clone());
                plan.sources.push(source_index(&column.source)?);
                plan.booleans
                    .push(dialect.needs_boolean_values(&column.data_type));
            }
            let create = SchemaChange::CreateTable {
                table: name.clone(),
                columns: columns
                    .iter()
                    .map(|column| ColumnDef {
                        name: column.name.clone(),
                        data_type: column.data_type.clone(),
                        nullable: !primary_key.contains(&column.name),
                        default: None,
                        auto_increment: false,
                        on_update: None,
                        comment: None,
                        collation: None,
                    })
                    .collect(),
                primary_key: primary_key.clone(),
            };
            let drop = SchemaChange::DropTable {
                table: name.clone(),
            };
            let statements =
                build_schema_changes(engine, schema, &[create, drop]).map_err(|invalid| {
                    ImportServiceError::InvalidNewTable {
                        source: invalid.error,
                    }
                })?;
            let mut sql = statements.into_iter().map(|statement| statement.sql);
            plan.create = sql.next();
            plan.drop = sql.next();
            Ok(plan)
        }
    }
}

/// The table column named `name`: exactly, or else ignoring case (MySQL compares names that way, and a
/// header typed by hand rarely matches the case).
fn find_column<'a>(
    columns: &'a [ColumnMeta],
    name: &str,
) -> Result<&'a ColumnMeta, ImportServiceError> {
    columns
        .iter()
        .find(|column| column.name == name)
        .or_else(|| {
            columns
                .iter()
                .find(|column| column.name.eq_ignore_ascii_case(name))
        })
        .ok_or_else(|| ImportServiceError::UnknownTargetColumn {
            name: name.to_owned(),
        })
}

impl Plan {
    fn empty(table: TableRef) -> Self {
        Self {
            table,
            columns: Vec::new(),
            sources: Vec::new(),
            booleans: Vec::new(),
            create: None,
            drop: None,
        }
    }

    /// A file row as the table row to insert.
    fn row(&self, file_row: &[Cell]) -> Vec<Cell> {
        self.sources
            .iter()
            .zip(&self.booleans)
            .map(|(&index, &boolean)| {
                let cell = file_row.get(index).cloned().unwrap_or(Cell::Null);
                if boolean { as_boolean(cell) } else { cell }
            })
            .collect()
    }
}

/// `true` and `false` (in any case) as booleans; anything else as it was, for the server to judge.
fn as_boolean(cell: Cell) -> Cell {
    let Cell::Text(text) = &cell else {
        return cell;
    };
    if text.eq_ignore_ascii_case("true") {
        return Cell::Bool(true);
    }
    if text.eq_ignore_ascii_case("false") {
        return Cell::Bool(false);
    }
    cell
}

/// Drops the table the import created, when the rollback did not take it away. A failure is only logged:
/// the import's own error is what the user needs to see.
async fn drop_created(session: &dyn Session, plan: &Plan, ddl_in_transaction: bool) {
    if ddl_in_transaction {
        return;
    }
    let Some(drop) = &plan.drop else {
        return;
    };
    if let Err(error) = run(session, drop).await {
        log::error!("dropping the table of a failed import failed: {error}");
    }
}

async fn run(session: &dyn Session, sql: &str) -> Result<(), DriverError> {
    execute(session, sql, &[]).await
}

async fn execute(session: &dyn Session, sql: &str, params: &[Cell]) -> Result<(), DriverError> {
    session.execute(sql, params, &DiscardSink).await.map(|_| ())
}

async fn rollback(session: &dyn Session) {
    if let Err(error) = run(session, "ROLLBACK").await {
        log::error!("ROLLBACK after a failed import failed: {error}");
    }
}

/// Inserts return no rows; anything a driver sends anyway is dropped.
struct DiscardSink;

impl BatchSink for DiscardSink {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, _rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        Ok(SinkFlow::Continue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::fake::FakeSession;
    use crate::import::{ColumnMapping, NewTableColumn};

    /// A file already in memory.
    struct Rows {
        columns: Vec<String>,
        rows: std::vec::IntoIter<Vec<Cell>>,
    }

    fn file(columns: &[&str], rows: Vec<Vec<Cell>>) -> Box<dyn RowReader> {
        Box::new(Rows {
            columns: columns.iter().map(|name| (*name).to_owned()).collect(),
            rows: rows.into_iter(),
        })
    }

    impl RowReader for Rows {
        fn columns(&self) -> &[String] {
            &self.columns
        }

        fn next_row(&mut self) -> Result<Option<Vec<Cell>>, ImportError> {
            Ok(self.rows.next())
        }
    }

    fn people(count: i64) -> Box<dyn RowReader> {
        let rows = (1..=count)
            .map(|id| {
                vec![
                    Cell::Text(id.to_string()),
                    Cell::Text(format!("person {id}")),
                ]
            })
            .collect();
        file(&["id", "name"], rows)
    }

    /// The fake's `public.items` has the columns `id` and `name`.
    fn into_items(mapping: &[(&str, &str)]) -> ImportTarget {
        ImportTarget::ExistingTable {
            schema: "public".into(),
            table: "items".into(),
            columns: mapping
                .iter()
                .map(|(source, target)| ColumnMapping {
                    source: (*source).into(),
                    target: (*target).into(),
                })
                .collect(),
        }
    }

    fn new_table() -> ImportTarget {
        ImportTarget::NewTable {
            schema: "app".into(),
            table: "people".into(),
            columns: vec![
                NewTableColumn {
                    source: "id".into(),
                    name: "id".into(),
                    data_type: "bigint".into(),
                },
                NewTableColumn {
                    source: "name".into(),
                    name: "full_name".into(),
                    data_type: "text".into(),
                },
            ],
            primary_key: vec!["id".into()],
        }
    }

    async fn import(
        session: &FakeSession,
        engine: EngineKind,
        reader: Box<dyn RowReader>,
        target: &ImportTarget,
    ) -> (Result<ImportSummary, ImportServiceError>, Vec<u64>) {
        let seen = Mutex::new(Vec::new());
        let progress = |rows| seen.lock().unwrap().push(rows);
        let result = import_rows(
            session,
            engine,
            reader,
            target,
            &AtomicBool::new(false),
            &progress,
        )
        .await;
        (result, seen.into_inner().unwrap())
    }

    fn inserts(session: &FakeSession) -> usize {
        session
            .executed()
            .iter()
            .filter(|sql| sql.starts_with("INSERT"))
            .count()
    }

    #[tokio::test]
    async fn imports_every_row_in_one_transaction_in_batches() {
        let session = FakeSession::with_rows(0, 1);

        let (result, progress) = import(
            &session,
            EngineKind::Postgres,
            people(1200),
            &into_items(&[("id", "id"), ("name", "name")]),
        )
        .await;

        assert_eq!(
            result.unwrap(),
            ImportSummary {
                rows_imported: 1200,
                created_table: false
            }
        );
        assert_eq!(progress, vec![500, 1000, 1200]);
        let executed = session.executed();
        assert_eq!(executed.first().map(String::as_str), Some("BEGIN"));
        assert_eq!(executed.last().map(String::as_str), Some("COMMIT"));
        assert_eq!(inserts(&session), 3);
        assert_eq!(
            executed[2].split(" VALUES ").next(),
            Some(r#"INSERT INTO "public"."items" ("id", "name")"#)
        );
    }

    #[tokio::test]
    async fn only_mapped_columns_go_in_and_names_match_ignoring_case() {
        let session = FakeSession::with_rows(0, 1);

        let (result, _) = import(
            &session,
            EngineKind::Postgres,
            people(1),
            &into_items(&[("name", "NAME")]),
        )
        .await;

        result.unwrap();
        assert!(
            session
                .executed()
                .contains(&r#"INSERT INTO "public"."items" ("name") VALUES ($1)"#.to_owned())
        );
    }

    #[tokio::test]
    async fn an_unknown_column_fails_before_the_transaction() {
        let session = FakeSession::with_rows(0, 1);

        let (missing_target, _) = import(
            &session,
            EngineKind::Postgres,
            people(1),
            &into_items(&[("id", "nope")]),
        )
        .await;
        let (missing_source, _) = import(
            &session,
            EngineKind::Postgres,
            people(1),
            &into_items(&[("nope", "id")]),
        )
        .await;
        let (nothing, _) =
            import(&session, EngineKind::Postgres, people(1), &into_items(&[])).await;

        assert!(matches!(
            missing_target,
            Err(ImportServiceError::UnknownTargetColumn { name }) if name == "nope"
        ));
        assert!(matches!(
            missing_source,
            Err(ImportServiceError::UnknownSourceColumn { name }) if name == "nope"
        ));
        assert!(matches!(nothing, Err(ImportServiceError::NothingToImport)));
        assert!(session.executed().is_empty());
    }

    #[tokio::test]
    async fn a_failing_row_is_found_one_by_one_and_everything_rolls_back() {
        let session = FakeSession::with_rows(0, 1).failing_on("INSERT");

        let (result, progress) = import(
            &session,
            EngineKind::Postgres,
            people(3),
            &into_items(&[("id", "id")]),
        )
        .await;

        assert!(matches!(
            result,
            Err(ImportServiceError::RowFailed {
                row: 1,
                source: DriverError::Query { .. }
            })
        ));
        assert!(progress.is_empty());
        let executed = session.executed();
        assert_eq!(
            executed.iter().map(String::as_str).collect::<Vec<_>>()[..4],
            [
                "BEGIN",
                "SAVEPOINT oxbow_import",
                r#"INSERT INTO "public"."items" ("id") VALUES ($1), ($2), ($3)"#,
                "ROLLBACK TO SAVEPOINT oxbow_import",
            ]
        );
        assert_eq!(executed.last().map(String::as_str), Some("ROLLBACK"));
    }

    #[tokio::test]
    async fn postgres_creates_the_new_table_inside_the_transaction() {
        let session = FakeSession::with_rows(0, 1);

        let (result, _) = import(&session, EngineKind::Postgres, people(2), &new_table()).await;

        assert!(result.unwrap().created_table);
        let executed = session.executed();
        assert_eq!(executed[0], "BEGIN");
        assert!(executed[1].starts_with(r#"CREATE TABLE "app"."people""#));
        assert!(executed[1].contains(r#""full_name" text"#));
        assert!(!executed.iter().any(|sql| sql.starts_with("DROP")));
    }

    #[tokio::test]
    async fn postgres_rolls_a_new_table_back_with_the_rows() {
        let session = FakeSession::with_rows(0, 1).failing_on("INSERT");

        let (result, _) = import(&session, EngineKind::Postgres, people(1), &new_table()).await;

        assert!(matches!(
            result,
            Err(ImportServiceError::RowFailed { row: 1, .. })
        ));
        assert!(!session.executed().iter().any(|sql| sql.starts_with("DROP")));
    }

    #[tokio::test]
    async fn mysql_creates_the_table_first_and_drops_it_when_a_row_fails() {
        let session = FakeSession::with_rows(0, 1).failing_on("INSERT");

        let (result, _) = import(&session, EngineKind::MySql, people(1), &new_table()).await;

        assert!(matches!(result, Err(ImportServiceError::RowFailed { .. })));
        let executed = session.executed();
        assert!(executed[0].starts_with("CREATE TABLE `app`.`people`"));
        assert_eq!(executed[1], "BEGIN");
        assert_eq!(
            executed.last().map(String::as_str),
            Some("DROP TABLE `app`.`people`")
        );
    }

    #[tokio::test]
    async fn an_invalid_new_table_sends_nothing() {
        let session = FakeSession::with_rows(0, 1);
        let ImportTarget::NewTable {
            schema,
            mut columns,
            primary_key,
            ..
        } = new_table()
        else {
            unreachable!()
        };
        columns[0].data_type = "int; DROP TABLE x".into();
        let target = ImportTarget::NewTable {
            schema,
            table: "people".into(),
            columns,
            primary_key,
        };

        let (result, _) = import(&session, EngineKind::Postgres, people(1), &target).await;

        assert!(matches!(
            result,
            Err(ImportServiceError::InvalidNewTable {
                source: DdlError::InvalidType { .. }
            })
        ));
        assert!(session.executed().is_empty());
    }

    #[tokio::test]
    async fn a_stop_before_the_start_sends_nothing() {
        let session = FakeSession::with_rows(0, 1);

        let result = import_rows(
            &session,
            EngineKind::Postgres,
            people(10),
            &into_items(&[("id", "id")]),
            &AtomicBool::new(true),
            &|_| {},
        )
        .await;

        assert!(matches!(result, Err(ImportServiceError::Cancelled)));
        assert!(session.executed().is_empty());
    }

    #[test]
    fn stopping_sets_the_flag_and_cancels_only_once_the_session_is_held() {
        let imports = RunningImports::default();
        assert!(!imports.stop("s1"));

        let running = imports.start("s1");
        assert!(!imports.stop("s1"), "still waiting for the session");
        assert!(running.cancelled().load(Ordering::SeqCst));

        running.holding();
        assert!(imports.stop("s1"));

        drop(running);
        assert!(!imports.stop("s1"));
    }

    #[test]
    fn true_and_false_text_become_booleans() {
        assert_eq!(as_boolean(Cell::Text("TRUE".into())), Cell::Bool(true));
        assert_eq!(as_boolean(Cell::Text("false".into())), Cell::Bool(false));
        assert_eq!(as_boolean(Cell::Text("1".into())), Cell::Text("1".into()));
        assert_eq!(as_boolean(Cell::Null), Cell::Null);
    }

    #[tokio::test]
    async fn mysql_sends_booleans_to_a_boolean_column_of_a_new_table() {
        let plan_target = ImportTarget::NewTable {
            schema: "app".into(),
            table: "flags".into(),
            columns: vec![NewTableColumn {
                source: "on".into(),
                name: "on".into(),
                data_type: "boolean".into(),
            }],
            primary_key: Vec::new(),
        };
        let session = FakeSession::with_rows(0, 1);
        let dialect = engine_dialect(EngineKind::MySql).import;

        let plan = plan(
            &session,
            EngineKind::MySql,
            dialect,
            &["on".into()],
            &plan_target,
        )
        .await
        .unwrap();

        assert_eq!(
            plan.row(&[Cell::Text("true".into())]),
            vec![Cell::Bool(true)]
        );
    }
}
