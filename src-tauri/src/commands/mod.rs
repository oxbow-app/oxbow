//! Tauri commands, the IPC contract with the frontend. Each one deserializes its arguments, calls a
//! service and maps the error; no logic lives here. Rust `snake_case` arguments are `camelCase` in
//! JavaScript (Tauri's default), and the TypeScript mirror of every type is in `src/app/core/ipc/` or a
//! feature's `ipc/` folder.
//!
//! Each domain module holds its own commands; what they share is here. Commands are registered by full path in `lib.rs` (`generate_handler!` needs the module the
//! `#[tauri::command]` macro expanded in).

pub mod app;
mod error;
mod query_stream;
pub mod schema_objects;

#[cfg(test)]
mod fixtures;

pub use crate::export::commands::{ExportEvent, ExportFileResult};
pub use crate::import::commands::ImportEvent;
pub use crate::sessions::commands::ApplyEditsResult;
pub use error::{CommandError, CommandFailure};
#[cfg(test)]
pub(crate) use fixtures::check_fixture;
pub use query_stream::{ChannelSink, QueryEvent};
