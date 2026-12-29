//! The Search Data tab. A search runs on a connection of its own, opened like the window's session, so the
//! window's session stays free and a search never joins its manual-commit transaction; `stop_data_search`
//! stops it.

use std::sync::Arc;

use tauri::State;
use tauri::ipc::Channel;

use crate::backup::RunningJobs;
use crate::commands::CommandError;
use crate::state::AppState;

use super::{SearchEvent, SearchRequest, SearchSummary, search_tables};

/// The searches running, by the id their tab chose, so Stop can reach them. Managed by Tauri.
#[derive(Default)]
pub struct DataSearchHost {
    jobs: RunningJobs,
}

/// Searches `request`'s tables for its value, on a connection opened like `session_id`'s, sending each table
/// searched and each match to `on_event`. `stop_data_search` with `search_id` ends it early; it then
/// resolves with `stopped`.
#[tauri::command]
pub async fn search_data(
    state: State<'_, AppState>,
    host: State<'_, DataSearchHost>,
    session_id: String,
    search_id: String,
    request: SearchRequest,
    on_event: Channel<SearchEvent>,
) -> Result<SearchSummary, CommandError> {
    // Registered before connecting, so Stop works while the connection opens.
    let job = host.jobs.start(&search_id);
    let side = state.sessions.pool.connect_like(&session_id, None).await?;
    job.attach(Arc::clone(&side.session));
    let progress = |event| {
        // A closed channel only means the tab was closed; the stop that follows ends the search.
        if let Err(error) = on_event.send(event) {
            log::debug!("data search channel closed: {error}");
        }
    };
    Ok(search_tables(
        &*side.session,
        side.engine,
        &request,
        job.cancelled(),
        &progress,
    )
    .await?)
}

/// Stops the search `search_id`: the table being searched and the ones after it. One that already ended, or
/// an unknown id, is fine.
#[tauri::command]
pub async fn stop_data_search(
    host: State<'_, DataSearchHost>,
    search_id: String,
) -> Result<(), CommandError> {
    let Some(session) = host.jobs.stop(&search_id) else {
        return Ok(());
    };
    Ok(session.cancel().await?)
}
