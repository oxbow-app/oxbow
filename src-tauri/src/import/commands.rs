//! Importing a file into a table: a preview first, then the import, which `stop_import` can stop.

use std::path::PathBuf;

use serde::Serialize;
use tauri::State;
use tauri::ipc::Channel;

use crate::import::{
    ImportError, ImportOptions, ImportPreview, ImportTarget, open_file, preview_file,
};
use crate::import::{ImportSummary, import_rows};
use crate::state::AppState;

use crate::commands::CommandError;

/// One message of a running import on its Tauri channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ImportEvent {
    /// Rows inserted so far (not committed until the import ends).
    #[serde(rename_all = "camelCase")]
    Progress { rows_imported: u64 },
}

/// The file's first rows, read as `options` say, with a column type for a new table in the session's
/// engine. Nothing is sent to the server.
#[tauri::command]
pub async fn preview_import(
    state: State<'_, AppState>,
    session_id: String,
    path: PathBuf,
    options: Option<ImportOptions>,
) -> Result<ImportPreview, CommandError> {
    let engine = state.sessions.pool.engine(&session_id)?;
    let options = options.unwrap_or_default();
    let preview = blocking(move || preview_file(&path, &options, engine)).await?;
    Ok(preview)
}

/// Imports every row of the file into `target`, all or nothing (see `import::import_rows`), sending
/// `progress` events to `on_event`.
#[tauri::command]
pub async fn import_file(
    state: State<'_, AppState>,
    session_id: String,
    path: PathBuf,
    options: Option<ImportOptions>,
    target: ImportTarget,
    on_event: Channel<ImportEvent>,
) -> Result<ImportSummary, CommandError> {
    let options = options.unwrap_or_default();
    let file = blocking(move || open_file(&path, &options)).await?;
    // Registered before waiting for the session, so Stop works while the import waits.
    let running = state.imports.start(&session_id);
    // The import commits on its own, which would end the user's open transaction.
    let exclusive = state
        .sessions
        .transactions
        .exclusive_outside_transaction(&session_id)
        .await?;
    running.holding();
    let progress = |rows_imported| {
        // A closed channel only means nobody watches the progress; the import goes on.
        if let Err(error) = on_event.send(ImportEvent::Progress { rows_imported }) {
            log::debug!("import channel closed: {error}");
        }
    };
    let summary = import_rows(
        &*exclusive.session,
        exclusive.engine,
        file.reader,
        &target,
        running.cancelled(),
        &progress,
    )
    .await?;
    Ok(summary)
}

/// Stops the session's import, if one runs: before its next statement, and the one running now if the
/// import already holds the session. Nothing it inserted is kept.
#[tauri::command]
pub async fn stop_import(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), CommandError> {
    if state.imports.stop(&session_id) {
        state.sessions.pool.cancel(&session_id).await?;
    }
    Ok(())
}

/// Runs file reading on the blocking pool.
async fn blocking<T: Send + 'static>(
    op: impl FnOnce() -> Result<T, ImportError> + Send + 'static,
) -> Result<T, ImportError> {
    tauri::async_runtime::spawn_blocking(op)
        .await
        .unwrap_or_else(|error| {
            Err(ImportError::FileUnreadable {
                message: error.to_string(),
            })
        })
}
