use std::path::Path;

use async_trait::async_trait;
use rusqlite::{Connection, OpenFlags};

use crate::domain::{ConnectionConfig, DriverError, EngineKind, UnreachableReason};
use crate::drivers::{Connector, Session};

use super::errors::driver_error;
use super::session::SqliteSession;

/// How long a statement waits for another process's lock before failing as busy.
const BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug, Default)]
pub struct SqliteConnector;

impl SqliteConnector {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl Connector for SqliteConnector {
    fn engine(&self) -> EngineKind {
        EngineKind::Sqlite
    }

    /// Opens the file at `config.database`. `password` and `via` mean nothing for a local file.
    async fn connect_via(
        &self,
        config: &ConnectionConfig,
        _password: Option<&str>,
        _via: Option<std::net::SocketAddr>,
    ) -> Result<Box<dyn Session>, DriverError> {
        let Some(path) = config.database.clone().filter(|path| !path.is_empty()) else {
            return Err(DriverError::Unreachable {
                message: "no database file was chosen".into(),
                reason: UnreachableReason::Other,
            });
        };
        let connection = tokio::task::spawn_blocking({
            let path = path.clone();
            let read_only = config.read_only;
            move || open(&path, read_only)
        })
        .await
        .map_err(|error| DriverError::Unreachable {
            message: error.to_string(),
            reason: UnreachableReason::Other,
        })??;
        Ok(Box::new(SqliteSession::new(connection, path)))
    }
}

/// Never creates the file: a mistyped path must fail, not leave an empty database behind. The flags leave
/// out `SQLITE_OPEN_URI`, so a path is only ever a path and cannot change how the file opens. A read-only
/// connection opens the file read only, which no statement can undo (an attached database opens the same way).
fn open(path: &str, read_only: bool) -> Result<Connection, DriverError> {
    if !Path::new(path).is_file() {
        return Err(DriverError::DatabaseNotFound {
            message: format!("no file at {path}"),
        });
    }
    let access = if read_only {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    } else {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    };
    let flags = access | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(path, flags).map_err(driver_error)?;
    connection
        .busy_timeout(BUSY_TIMEOUT)
        .map_err(driver_error)?;
    // Foreign keys are off by default in SQLite, for compatibility only. A file can come from anywhere, so
    // its views and triggers may not call functions SQLite marks as unsafe.
    connection
        .execute_batch("PRAGMA foreign_keys = ON; PRAGMA trusted_schema = OFF;")
        .map_err(driver_error)?;
    // Opening reads nothing: a file that is not a database only fails here.
    connection
        .query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))
        .map_err(driver_error)?;
    Ok(connection)
}
