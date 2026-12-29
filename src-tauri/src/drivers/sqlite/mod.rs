//! The SQLite driver, on `rusqlite` with SQLite compiled in, so every platform runs the same version.
//!
//! A database is a file: `ConnectionConfig::database` holds its path, and there is no server, user, TLS or
//! tunnel. SQLite is synchronous, so each statement runs on a blocking thread and hands its rows to the
//! async side through a bounded channel.

mod backup;
mod connector;
mod errors;
mod introspection;
mod located;
mod session;
mod values;

pub use connector::SqliteConnector;
