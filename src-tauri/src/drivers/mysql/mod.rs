//! The MySQL driver, on mysql_async with rustls for TLS.
//!
//! Everything mysql_async stays in this folder: callers get a `Box<dyn Session>` from `MySqlConnector` and
//! only see `domain` types.

mod backup;
mod connector;
mod continuity;
mod databases;
mod errors;
mod estimate;
mod geometry;
mod guards;
mod introspection;
mod located;
mod login;
mod objects;
mod params;
mod session;
mod structure;
mod tls;
mod types;
mod zone;

pub use connector::MySqlConnector;
pub use session::MySqlSession;
