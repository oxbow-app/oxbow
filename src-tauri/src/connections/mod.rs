//! Saved connections, kept in one JSON file.

pub mod commands;
mod group;
pub mod import;
mod layout;
mod service;
mod store;

pub use group::ConnectionGroup;
pub use layout::{ConnectionLayout, LayoutEntry};
pub use service::{ConnectionService, ConnectionServiceError};
pub use store::{ConnectionStore, ConnectionStoreError};
