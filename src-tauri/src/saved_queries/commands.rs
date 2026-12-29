//! Saved queries of the sidebar's Queries section, and their folders. `async` so the file access runs on the async
//! runtime, not on the main (UI) thread.

use tauri::State;

use crate::domain::DiagramLayout;
use crate::saved_queries::QueryDraft;
use crate::saved_queries::{OpenTabs, QueryFolder, SavedQuery};
use crate::state::AppState;

use crate::commands::CommandError;
use crate::history::commands::now_ms;

/// The queries saved for `connection_id`, in the order they were first saved.
#[tauri::command]
pub async fn list_saved_queries(
    state: State<'_, AppState>,
    connection_id: String,
) -> Result<Vec<SavedQuery>, CommandError> {
    Ok(state.saved_queries.list(&connection_id)?)
}

/// Saves a new query (no `id`, in `folder_id` when given) or replaces the SQL and name of an existing one;
/// returns what was stored.
#[tauri::command]
pub async fn save_query(
    state: State<'_, AppState>,
    connection_id: String,
    id: Option<String>,
    name: String,
    sql: String,
    folder_id: Option<String>,
) -> Result<SavedQuery, CommandError> {
    let draft = QueryDraft {
        connection_id: &connection_id,
        id: id.as_deref(),
        name: &name,
        sql: &sql,
        folder_id: folder_id.as_deref(),
    };
    Ok(state.saved_queries.save(draft, now_ms())?)
}

/// Renames a saved query; its SQL is kept.
#[tauri::command]
pub async fn rename_query(
    state: State<'_, AppState>,
    connection_id: String,
    id: String,
    name: String,
) -> Result<SavedQuery, CommandError> {
    Ok(state
        .saved_queries
        .rename(&connection_id, &id, &name, now_ms())?)
}

/// Deletes a saved query; a query that is already gone is fine.
#[tauri::command]
pub async fn delete_query(
    state: State<'_, AppState>,
    connection_id: String,
    id: String,
) -> Result<(), CommandError> {
    Ok(state.saved_queries.delete(&connection_id, &id)?)
}

/// Puts a saved query in the folder `folder_id`, or leaves it loose with none.
#[tauri::command]
pub async fn move_query(
    state: State<'_, AppState>,
    connection_id: String,
    id: String,
    folder_id: Option<String>,
) -> Result<SavedQuery, CommandError> {
    Ok(state
        .saved_queries
        .move_query(&connection_id, &id, folder_id.as_deref())?)
}

/// The folders of the connection's saved queries, in the order they were created.
#[tauri::command]
pub async fn list_query_folders(
    state: State<'_, AppState>,
    connection_id: String,
) -> Result<Vec<QueryFolder>, CommandError> {
    Ok(state.saved_queries.folders(&connection_id)?)
}

/// Creates an empty, unfolded folder for the connection's saved queries.
#[tauri::command]
pub async fn create_query_folder(
    state: State<'_, AppState>,
    connection_id: String,
    name: String,
) -> Result<QueryFolder, CommandError> {
    Ok(state
        .saved_queries
        .create_folder(&connection_id, &name, now_ms())?)
}

/// Renames a folder of saved queries.
#[tauri::command]
pub async fn rename_query_folder(
    state: State<'_, AppState>,
    connection_id: String,
    id: String,
    name: String,
) -> Result<QueryFolder, CommandError> {
    Ok(state
        .saved_queries
        .rename_folder(&connection_id, &id, &name)?)
}

/// Remembers whether a folder of saved queries is folded in the sidebar.
#[tauri::command]
pub async fn set_query_folder_collapsed(
    state: State<'_, AppState>,
    connection_id: String,
    id: String,
    collapsed: bool,
) -> Result<(), CommandError> {
    Ok(state
        .saved_queries
        .set_folder_collapsed(&connection_id, &id, collapsed)?)
}

/// Deletes a folder of saved queries; its queries stay, loose. A folder that is already gone is fine.
#[tauri::command]
pub async fn delete_query_folder(
    state: State<'_, AppState>,
    connection_id: String,
    id: String,
) -> Result<(), CommandError> {
    Ok(state.saved_queries.delete_folder(&connection_id, &id)?)
}

/// The user's own order of the connection's folders and saved queries, by id; empty until one is saved.
#[tauri::command]
pub async fn load_query_order(
    state: State<'_, AppState>,
    connection_id: String,
) -> Result<Vec<String>, CommandError> {
    Ok(state.saved_queries.order(&connection_id)?)
}

/// Replaces the user's own order of the connection's folders and saved queries.
#[tauri::command]
pub async fn save_query_order(
    state: State<'_, AppState>,
    connection_id: String,
    order: Vec<String>,
) -> Result<(), CommandError> {
    Ok(state.saved_queries.save_order(&connection_id, order)?)
}

/// The tabs the connection had open when they were last saved, to reopen them on connect.
#[tauri::command]
pub async fn load_open_tabs(
    state: State<'_, AppState>,
    connection_id: String,
) -> Result<OpenTabs, CommandError> {
    Ok(state.saved_queries.open_tabs(&connection_id)?)
}

/// Remembers the connection's open tabs; the next connect reopens them.
#[tauri::command]
pub async fn save_open_tabs(
    state: State<'_, AppState>,
    connection_id: String,
    tabs: OpenTabs,
) -> Result<(), CommandError> {
    Ok(state.saved_queries.save_open_tabs(&connection_id, tabs)?)
}

/// Where the tables of `schema`'s diagram were left on the connection; empty the first time.
#[tauri::command]
pub async fn load_diagram_layout(
    state: State<'_, AppState>,
    connection_id: String,
    schema: String,
) -> Result<DiagramLayout, CommandError> {
    Ok(state
        .saved_queries
        .diagram_layout(&connection_id, &schema)?)
}

/// Remembers where the tables of `schema`'s diagram are; an empty layout forgets them.
#[tauri::command]
pub async fn save_diagram_layout(
    state: State<'_, AppState>,
    connection_id: String,
    schema: String,
    layout: DiagramLayout,
) -> Result<(), CommandError> {
    Ok(state
        .saved_queries
        .save_diagram_layout(&connection_id, &schema, layout)?)
}
