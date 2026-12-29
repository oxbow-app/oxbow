//! Statement splitting for the editor. Every offset in and out is a UTF-16 code unit offset (a JavaScript
//! string index), never a byte offset; see `sql::service`.
//!
//! `async` so a large script is split on the async runtime instead of the main (UI) thread.

use crate::domain::EngineKind;
use crate::sql::service as script_service;
use crate::sql::{self, Utf16Span};

#[tauri::command]
pub async fn split_statements(engine: EngineKind, script: String) -> Vec<Utf16Span> {
    script_service::split_statements(engine, &script)
}

/// The statement under `cursor` (a UTF-16 offset), or `null` when the script has none.
#[tauri::command]
pub async fn statement_at(engine: EngineKind, script: String, cursor: usize) -> Option<Utf16Span> {
    script_service::statement_at(engine, &script, cursor)
}

/// The query parameters of `statements` (`:name`, and `?` where the engine uses it), each name once, in the
/// order they first appear: what to ask the user for before running them.
#[tauri::command]
pub async fn statement_parameters(engine: EngineKind, statements: Vec<String>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in statements
        .iter()
        .flat_map(|statement| sql::parameter_names(engine, statement))
    {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// The errors `script` holds before it runs: certain syntax errors, and names `catalog` does not have
/// (checked only when it is given). `columnsNeeded` lists tables whose columns would let it check more.
#[tauri::command]
pub async fn check_sql(
    engine: EngineKind,
    script: String,
    catalog: Option<sql::Catalog>,
) -> sql::ScriptCheck {
    sql::check_script(engine, &script, catalog.as_ref())
}
