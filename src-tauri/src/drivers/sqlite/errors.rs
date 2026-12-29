use rusqlite::ffi::ErrorCode;

use crate::domain::DriverError;

/// Whether `error` is SQLite reporting that `interrupt` stopped the statement.
pub(super) fn is_interrupt(error: &rusqlite::Error) -> bool {
    error.sqlite_error_code() == Some(ErrorCode::OperationInterrupted)
}

/// Every failure of a local file is the engine's answer to a statement, so it maps to `Query`, with SQLite's
/// extended result code.
pub(super) fn driver_error(error: rusqlite::Error) -> DriverError {
    let code = error
        .sqlite_error()
        .map(|failure| failure.extended_code.to_string());
    DriverError::Query {
        message: error.to_string(),
        code,
    }
}
