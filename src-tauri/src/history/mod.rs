//! The query history: its file, its service and its commands.

pub mod commands;
mod entry;
mod service;

pub use entry::HistoryEntry;
pub use service::{HISTORY_CAP, HistoryError, HistoryService};
