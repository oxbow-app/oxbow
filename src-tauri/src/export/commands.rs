//! Exporting results: as text for the clipboard, or to a file.

use std::path::PathBuf;

use serde::Serialize;
use tauri::State;
use tauri::ipc::Channel;

use crate::export::ExportSource;
use crate::export::service as export_service;
use crate::export::{ExportFormat, ExportOptions};
use crate::state::AppState;

use crate::commands::CommandError;

/// One message of a running file export on its Tauri channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExportEvent {
    /// Rows written so far, while a re-run streams into the file.
    #[serde(rename_all = "camelCase")]
    Progress { rows_written: u64 },
}

/// What `export_to_file` reports once the file is in place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportFileResult {
    pub rows_written: u64,
}

/// The export as text, for Copy. Only rows already loaded (a buffered result or rows the frontend sends);
/// it never runs the query again, and Excel, a binary format, is rejected.
#[tauri::command]
pub fn export_to_string(
    state: State<'_, AppState>,
    source: ExportSource,
    format: ExportFormat,
    options: Option<ExportOptions>,
) -> Result<String, CommandError> {
    let options = options.unwrap_or_default();
    Ok(export_service::export_to_string(
        &state.sessions.pool,
        &state.sessions.runner,
        &source,
        format,
        &options,
    )?)
}

/// Writes the export to `path` (from the save panel), atomically. A re-run source streams every row and
/// sends `progress` events to `on_event`; `cancel_statement` on its session stops it and leaves no file.
#[tauri::command]
pub async fn export_to_file(
    state: State<'_, AppState>,
    source: ExportSource,
    format: ExportFormat,
    options: Option<ExportOptions>,
    path: PathBuf,
    on_event: Channel<ExportEvent>,
) -> Result<ExportFileResult, CommandError> {
    let options = options.unwrap_or_default();
    let progress = |rows_written| {
        // A closed channel only means nobody watches the progress; the file is still written.
        if let Err(error) = on_event.send(ExportEvent::Progress { rows_written }) {
            log::debug!("export channel closed: {error}");
        }
    };
    let rows_written = export_service::export_to_file(
        &state.sessions.pool,
        &state.sessions.runner,
        &source,
        format,
        &options,
        &path,
        &progress,
    )
    .await?;
    Ok(ExportFileResult { rows_written })
}
