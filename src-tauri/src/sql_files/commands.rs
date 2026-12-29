//! `.sql` files for File › Open…, Save and Save As…. The paths come from the native open and save panels.
//! `async` so the file access runs on the async runtime, not on the main (UI) thread.

use std::path::PathBuf;

use crate::commands::CommandError;
use crate::sql_files::{self, FileStamp, SqlFile};

/// Reads a `.sql` file and the stamp it has now.
#[tauri::command]
pub async fn read_sql_file(path: PathBuf) -> Result<SqlFile, CommandError> {
    Ok(sql_files::read_file(&path)?)
}

/// Writes a `.sql` file. With `expected` (Save), refuses when the file changed on disk since that stamp;
/// without it (Save As), replaces whatever is there. Returns the new stamp.
#[tauri::command]
pub async fn write_sql_file(
    path: PathBuf,
    text: String,
    expected: Option<FileStamp>,
) -> Result<FileStamp, CommandError> {
    Ok(sql_files::write_file(&path, &text, expected)?)
}

/// The stamp a `.sql` file has now; `null` when it is gone.
#[tauri::command]
pub async fn sql_file_stamp(path: PathBuf) -> Result<Option<FileStamp>, CommandError> {
    Ok(sql_files::file_stamp(&path)?)
}
