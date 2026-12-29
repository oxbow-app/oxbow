//! The PostgreSQL driver, on tokio-postgres with rustls for TLS.
//!
//! Everything tokio-postgres stays in this folder: callers get a `Box<dyn Session>` from
//! `PostgresConnector` and only see `domain` types.

mod backup;
mod connector;
mod continuity;
mod databases;
mod errors;
mod estimate;
mod introspection;
mod located;
mod login;
mod objects;
mod params;
mod session;
mod sources;
mod structure;
mod tls;
mod types;

pub use connector::PostgresConnector;
pub use session::PostgresSession;
