//! The query history. Recording happens in `run_statement` (see `sessions::commands`); these commands read
//! it and delete from it. `async` so the file access runs on the async runtime, not on the main (UI) thread.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::State;

use crate::history::HistoryEntry;
use crate::sessions::{RunResult, SessionError};
use crate::state::AppState;

use crate::commands::CommandError;

/// Most entries one `list_history` call returns, whatever `limit` asks for.
const MAX_LIMIT: usize = 1_000;

/// Entries newest first. `connection_id` keeps one connection's entries; `search` keeps the ones whose SQL
/// contains the text (ignoring case); `limit` is clamped to 1,000.
#[tauri::command]
pub async fn list_history(
    state: State<'_, AppState>,
    connection_id: Option<String>,
    search: Option<String>,
    limit: usize,
) -> Result<Vec<HistoryEntry>, CommandError> {
    Ok(state.history.list(
        connection_id.as_deref(),
        search.as_deref(),
        limit.min(MAX_LIMIT),
    )?)
}

/// Deletes one history entry, the newest equal to `entry`.
#[tauri::command]
pub async fn delete_history_entry(
    state: State<'_, AppState>,
    entry: HistoryEntry,
) -> Result<(), CommandError> {
    Ok(state.history.remove(&entry)?)
}

/// Deletes every history entry.
#[tauri::command]
pub async fn clear_history(state: State<'_, AppState>) -> Result<(), CommandError> {
    Ok(state.history.clear()?)
}

/// Now, in milliseconds since the Unix epoch.
pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

/// Adds the statement that just ran to the history. A history that cannot be written never fails the
/// run: the problem is logged and the statement's own result goes on.
pub(crate) fn record_run(
    state: &AppState,
    session_id: &str,
    sql: &str,
    executed_at_ms: u64,
    elapsed: Duration,
    outcome: &Result<RunResult, SessionError>,
) {
    // A session that no longer exists has no connection to attribute the statement to.
    let Some(connection_id) = state
        .sessions
        .pool
        .list()
        .into_iter()
        .find(|open| open.session_id == session_id)
        .map(|open| open.connection_id)
    else {
        return;
    };
    let (rows, error) = match outcome {
        Ok(result) => (
            Some(
                result
                    .summary
                    .rows_affected
                    .unwrap_or(result.summary.rows_returned),
            ),
            None,
        ),
        Err(error) => (None, Some(error.to_string())),
    };
    let entry = HistoryEntry {
        sql: sql.to_owned(),
        connection_id,
        executed_at_ms,
        duration_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
        rows,
        error,
    };
    if let Err(error) = state.history.append(&entry) {
        log::warn!("could not record the statement in the history: {error}");
    }
}
