//! Open sessions: running statements, cancelling them, reading the schema, applying grid edits and
//! changing the schema.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Runtime, State};

use crate::ddl::{DdlStatement, SchemaChange};
use crate::domain::{
    Cell, ColumnMeta, DatabaseInfo, SchemaDiagram, SchemaTree, SortKey, TableStructure, TableView,
};
use crate::edits::EditPreview;
use crate::edits::{KeyValue, PendingChange, TableRef};
use crate::sessions::{
    BrowseResult, ConnectionListener, ConnectionStatus, FetchMoreResult, FetchedPage, KeyRow,
    KeysetCursor, PageRequest, RunResult, TableRowCount, TableTarget, TransactionListener,
    TransactionState,
};
use crate::state::{AppState, SessionListeners};

use crate::commands::{ChannelSink, CommandError, QueryEvent};
use crate::history::commands as history;

/// What `apply_edits` reports once the transaction committed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyEditsResult {
    pub rows_affected: u64,
}

/// The event that tells the window about a session's connection: a `ConnectionEvent` payload
/// (`reconnecting`, `reconnected`, `reconnectFailed`, each with the `sessionId`).
pub const SESSION_CONNECTION_EVENT: &str = "session-connection";

/// The event that tells the window about a session's transaction: a `TransactionEvent` payload (the
/// `sessionId` and its `TransactionState`).
pub const SESSION_TRANSACTION_EVENT: &str = "session-transaction";

/// Forwards the session service's connection and transaction events to every window.
pub fn session_listeners<R: Runtime>(app: &AppHandle<R>) -> SessionListeners {
    let connection_app = app.clone();
    let connection: ConnectionListener = Arc::new(move |event| {
        if let Err(error) = connection_app.emit(SESSION_CONNECTION_EVENT, &event) {
            log::error!("could not send a session connection event to the window: {error}");
        }
    });
    let transaction_app = app.clone();
    let transaction: TransactionListener = Arc::new(move |event| {
        if let Err(error) = transaction_app.emit(SESSION_TRANSACTION_EVENT, &event) {
            log::error!("could not send a session transaction event to the window: {error}");
        }
    });
    SessionListeners {
        connection,
        transaction,
    }
}

/// Opens a session for the saved connection and returns its id. It belongs to the calling window, which
/// closes it if it loads again (see `lib.rs`).
#[tauri::command]
pub async fn open_session(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    connection_id: String,
) -> Result<String, CommandError> {
    Ok(state
        .sessions
        .pool
        .open_for_window(&connection_id, window.label())
        .await?)
}

/// The databases of the server the session is connected to, with the current one flagged.
#[tauri::command]
pub async fn list_databases(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<DatabaseInfo>, CommandError> {
    Ok(state.sessions.catalog.list_databases(&session_id).await?)
}

/// Moves the session to another database: opens a new session on it, closes the old one and returns the new
/// session's id. The saved connection does not change.
#[tauri::command]
pub async fn switch_database(
    state: State<'_, AppState>,
    session_id: String,
    database: String,
) -> Result<String, CommandError> {
    Ok(state
        .sessions
        .pool
        .switch_database(&session_id, &database)
        .await?)
}

#[tauri::command]
pub async fn close_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), CommandError> {
    Ok(state.sessions.pool.close(&session_id).await?)
}

/// Runs one statement once. Columns and the first page of rows go to `on_event` as they arrive, then
/// `progress` events while the rest buffers (up to the row cap); the result is the buffered result's id and
/// counts. Further pages come from `fetch_page`.
///
/// `parameters` holds the values of the query parameters the SQL names (`:name`, `?`); with them the SQL
/// is bound first and `params` is ignored. The history keeps the SQL as written.
///
/// A schema change while a transaction is open, on an engine that commits the transaction before it, is
/// refused (`transactionRefused`, `implicitCommit`) unless `allow_implicit_commit` says the user accepted it.
#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "a Tauri command takes each IPC argument separately"
)]
pub async fn run_statement(
    state: State<'_, AppState>,
    session_id: String,
    sql: String,
    params: Vec<Cell>,
    parameters: Option<HashMap<String, Cell>>,
    page_size: Option<u64>,
    allow_implicit_commit: Option<bool>,
    on_event: Channel<QueryEvent>,
) -> Result<RunResult, CommandError> {
    let (statement, params) = match parameters {
        Some(values) => {
            let bound = state
                .sessions
                .runner
                .bind_parameters(&session_id, &sql, &values)?;
            (bound.sql, bound.params)
        }
        None => (sql.clone(), params),
    };
    let sink = Arc::new(ChannelSink::new(on_event));
    let started = Instant::now();
    let executed_at_ms = history::now_ms();
    let progress = Arc::clone(&sink);
    let progress = Arc::new(move |buffered| progress.progress(buffered));
    let outcome = if allow_implicit_commit.unwrap_or(false) {
        state
            .sessions
            .runner
            .run_allowing_implicit_commit(
                &session_id,
                &statement,
                &params,
                page_size,
                sink,
                progress,
            )
            .await
    } else {
        state
            .sessions
            .runner
            .run(&session_id, &statement, &params, page_size, sink, progress)
            .await
    };
    history::record_run(
        &state,
        &session_id,
        &sql,
        executed_at_ms,
        started.elapsed(),
        &outcome,
    );
    Ok(outcome?)
}

/// Reads on from a result paused at the row cap: `rows` more, or every remaining row when `null`. How many
/// rows the result holds goes to `on_event` as `progress` while they arrive. Stop (`cancel_statement`) ends
/// it early, keeping what it read.
#[tauri::command]
pub async fn fetch_more(
    state: State<'_, AppState>,
    result_id: String,
    rows: Option<u64>,
    on_event: Channel<QueryEvent>,
) -> Result<FetchMoreResult, CommandError> {
    let sink = ChannelSink::new(on_event);
    Ok(state
        .sessions
        .runner
        .fetch_more(
            &result_id,
            rows,
            Arc::new(move |buffered| sink.progress(buffered)),
        )
        .await?)
}

/// One page (`page_size` rows, default 100, maximum 500) of a buffered result, from memory; never touches the database.
#[tauri::command]
pub fn fetch_page(
    state: State<'_, AppState>,
    result_id: String,
    offset: u64,
    page_size: Option<u64>,
) -> Result<FetchedPage, CommandError> {
    Ok(state
        .sessions
        .runner
        .fetch_page(&result_id, offset, page_size)?)
}

/// Sorts a buffered result in memory (an empty `sort` brings back the database's order) and resolves with the
/// keys it applied; later pages and exports follow that order. Only the rows loaded so far are sorted; a
/// `fetch_more` sorts its rows in when it ends.
#[tauri::command]
pub async fn sort_result(
    state: State<'_, AppState>,
    result_id: String,
    sort: Vec<SortKey>,
) -> Result<Vec<SortKey>, CommandError> {
    Ok(state.sessions.runner.sort_result(&result_id, sort).await?)
}

/// Frees a buffered result. Unknown ids are ignored.
#[tauri::command]
pub fn release_result(state: State<'_, AppState>, result_id: String) {
    state.sessions.runner.release_result(&result_id);
}

/// One page of a table, `SELECT * ... [WHERE (filter)] ORDER BY <sort keys>, <primary key> LIMIT 101 OFFSET
/// offset`, or, with a `cursor` from the page next to it, read by key without the OFFSET; the rows go to
/// `on_event`. A missing `view` is the whole table in key order.
#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "a Tauri command takes each field of its IPC payload as an argument"
)]
pub async fn browse_table(
    state: State<'_, AppState>,
    session_id: String,
    schema: String,
    table: String,
    view: Option<TableView>,
    offset: u64,
    page_size: Option<u64>,
    cursor: Option<KeysetCursor>,
    on_event: Channel<QueryEvent>,
) -> Result<BrowseResult, CommandError> {
    let sink = ChannelSink::new(on_event);
    let view = view.unwrap_or_default();
    let target = TableTarget {
        schema: &schema,
        table: &table,
        view: &view,
    };
    Ok(state
        .sessions
        .tables
        .browse_table(
            &session_id,
            target,
            PageRequest {
                offset,
                page_size,
                cursor: cursor.as_ref(),
            },
            &sink,
        )
        .await?)
}

/// Counts the rows a table tab's view shows, `SELECT COUNT(*) ... [WHERE (filter)]`, on a connection of its
/// own under the connection's query timeout. `count_id` (chosen by the caller) is what `cancel_row_count`
/// stops it by.
#[tauri::command]
pub async fn count_table_rows(
    state: State<'_, AppState>,
    session_id: String,
    count_id: String,
    schema: String,
    table: String,
    view: Option<TableView>,
) -> Result<TableRowCount, CommandError> {
    let view = view.unwrap_or_default();
    let target = TableTarget {
        schema: &schema,
        table: &table,
        view: &view,
    };
    let rows = state
        .sessions
        .tables
        .count_table_rows(&session_id, &count_id, target)
        .await?;
    Ok(TableRowCount { rows })
}

/// Stops a running `count_table_rows`; a no-op once it ended.
#[tauri::command]
pub async fn cancel_row_count(
    state: State<'_, AppState>,
    count_id: String,
) -> Result<(), CommandError> {
    Ok(state.sessions.tables.cancel_row_count(&count_id).await?)
}

#[tauri::command]
pub async fn cancel_statement(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), CommandError> {
    Ok(state.sessions.pool.cancel(&session_id).await?)
}

/// The time zone the session shows zoned timestamps in (`null` when it has none).
#[tauri::command]
pub fn session_time_zone(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Option<String>, CommandError> {
    Ok(state.sessions.pool.time_zone(&session_id)?)
}

/// Whether the session's connection is `connected`, `reconnecting` or `lost`, for a UI that missed the
/// `session-connection` events.
#[tauri::command]
pub fn session_connection_status(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<ConnectionStatus, CommandError> {
    Ok(state.sessions.pool.connection_status(&session_id)?)
}

/// Checks the session's connection now and replaces it if it was lost (a "Reconnect" button); returns the
/// status afterwards. A failed reconnect is an error (`unreachable`, `authenticationFailed`, ...).
#[tauri::command]
pub async fn reconnect_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<ConnectionStatus, CommandError> {
    Ok(state.sessions.pool.reconnect(&session_id).await?)
}

#[tauri::command]
pub async fn load_schema(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<SchemaTree, CommandError> {
    Ok(state.sessions.catalog.schema(&session_id).await?)
}

#[tauri::command]
pub async fn load_columns(
    state: State<'_, AppState>,
    session_id: String,
    schema: String,
    table: String,
) -> Result<Vec<ColumnMeta>, CommandError> {
    Ok(state
        .sessions
        .catalog
        .columns(&session_id, &schema, &table)
        .await?)
}

/// Columns, keys, indexes, foreign keys (both directions), constraints, triggers and DDL of one table or
/// view, for the Structure tab.
#[tauri::command]
pub async fn load_table_structure(
    state: State<'_, AppState>,
    session_id: String,
    schema: String,
    table: String,
) -> Result<TableStructure, CommandError> {
    Ok(state
        .sessions
        .catalog
        .table_structure(&session_id, &schema, &table)
        .await?)
}

/// Every table and view of `schema` with its columns, keys and indexes, and the foreign keys between them,
/// for the diagram.
#[tauri::command]
pub async fn load_schema_diagram(
    state: State<'_, AppState>,
    session_id: String,
    schema: String,
) -> Result<SchemaDiagram, CommandError> {
    Ok(state
        .sessions
        .catalog
        .schema_diagram(&session_id, &schema)
        .await?)
}

/// Applies grid edits to `table` in one transaction (see `crate::edits::apply_edits`).
#[tauri::command]
pub async fn apply_edits(
    state: State<'_, AppState>,
    session_id: String,
    table: TableRef,
    changes: Vec<PendingChange>,
) -> Result<ApplyEditsResult, CommandError> {
    let exclusive = state
        .sessions
        .transactions
        .exclusive_for_changes(&session_id)
        .await?;
    let rows_affected =
        crate::edits::apply_edits(&*exclusive.session, exclusive.engine, &table, &changes).await;
    drop(exclusive);
    let count = if rows_affected.is_ok() {
        u64::try_from(changes.len()).unwrap_or(u64::MAX)
    } else {
        0
    };
    state
        .sessions
        .transactions
        .count_statements_of(&session_id, count)?;
    Ok(ApplyEditsResult {
        rows_affected: rows_affected?,
    })
}

/// The statements `apply_edits` would run for `changes` on this session's engine, each with its values
/// written inline for display (see `crate::edits::preview_edits`). Nothing is sent to the server.
#[tauri::command]
pub fn preview_edits(
    state: State<'_, AppState>,
    session_id: String,
    table: TableRef,
    changes: Vec<PendingChange>,
) -> Result<Vec<EditPreview>, CommandError> {
    let engine = state.sessions.pool.engine(&session_id)?;
    Ok(crate::edits::preview_edits(engine, &table, &changes)?)
}

/// A table tab's filter selecting the row with this key, in this session's engine: the referenced row of a
/// foreign key, or the rows referencing one (`"a" = 1 AND "b" = 'x'`). Nothing is sent to the server.
#[tauri::command]
pub fn row_key_filter(
    state: State<'_, AppState>,
    session_id: String,
    key: Vec<KeyValue>,
) -> Result<Option<String>, CommandError> {
    let engine = state.sessions.pool.engine(&session_id)?;
    Ok(crate::edits::key_filter(engine, &[key.as_slice()]))
}

/// The row of `table` whose `key` columns hold these values, with the table's columns: the row a foreign key
/// points at, for the grid's peek. `values` is empty when no row has the key.
#[tauri::command]
pub async fn load_key_row(
    state: State<'_, AppState>,
    session_id: String,
    table: TableRef,
    key: Vec<KeyValue>,
) -> Result<KeyRow, CommandError> {
    let schema = table.schema.unwrap_or_default();
    Ok(state
        .sessions
        .tables
        .key_row(&session_id, &schema, &table.table, &key)
        .await?)
}

/// Applies the schema changes made in the diagram to tables of `schema` (see
/// `crate::ddl::apply_schema_changes`): all or nothing on PostgreSQL, statement by statement on MySQL.
#[tauri::command]
pub async fn apply_schema_changes(
    state: State<'_, AppState>,
    session_id: String,
    schema: String,
    changes: Vec<SchemaChange>,
) -> Result<(), CommandError> {
    // The changes commit on their own, which would end the user's open transaction.
    let exclusive = state
        .sessions
        .transactions
        .exclusive_outside_transaction(&session_id)
        .await?;
    crate::ddl::apply_schema_changes(&*exclusive.session, exclusive.engine, &schema, &changes)
        .await?;
    Ok(())
}

/// The DDL `apply_schema_changes` would run for `changes` on this session's engine. Nothing is sent to
/// the server.
#[tauri::command]
pub fn preview_schema_changes(
    state: State<'_, AppState>,
    session_id: String,
    schema: String,
    changes: Vec<SchemaChange>,
) -> Result<Vec<DdlStatement>, CommandError> {
    let engine = state.sessions.pool.engine(&session_id)?;
    Ok(crate::ddl::preview_schema_changes(
        engine, &schema, &changes,
    )?)
}

/// The session's commit mode and its open transaction, for a window that missed the `session-transaction`
/// events.
#[tauri::command]
pub fn transaction_state(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<TransactionState, CommandError> {
    Ok(state.sessions.transactions.transaction_state(&session_id)?)
}

/// Turns manual commit mode on or off for the session (every tab of the window shares it).
#[tauri::command]
pub fn set_manual_commit(
    state: State<'_, AppState>,
    session_id: String,
    manual: bool,
) -> Result<TransactionState, CommandError> {
    Ok(state
        .sessions
        .transactions
        .set_manual_commit(&session_id, manual)?)
}

/// Whether manual commit mode opens the transaction before plain reads too (Settings > General).
#[tauri::command]
pub fn set_begin_on_reads(
    state: State<'_, AppState>,
    session_id: String,
    begin_on_reads: bool,
) -> Result<(), CommandError> {
    Ok(state
        .sessions
        .transactions
        .set_begin_on_reads(&session_id, begin_on_reads)?)
}

/// Commits the session's open transaction.
#[tauri::command]
pub async fn commit_transaction(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<TransactionState, CommandError> {
    Ok(state.sessions.transactions.commit(&session_id).await?)
}

/// Rolls back the session's open transaction.
#[tauri::command]
pub async fn rollback_transaction(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<TransactionState, CommandError> {
    Ok(state.sessions.transactions.rollback(&session_id).await?)
}
