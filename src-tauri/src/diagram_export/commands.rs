//! The command behind Export Diagram…. `async` so the file access runs on the async runtime, not on the
//! main (UI) thread.

use std::io::{Error, ErrorKind};
use std::path::PathBuf;

use percent_encoding::percent_decode_str;
use tauri::ipc::{InvokeBody, Request};

use crate::commands::CommandError;
use crate::diagram_export::write_image;
use crate::sql_files::SqlFileError;

/// The header that carries the destination, percent-encoded: the body is the file's raw bytes, so the image
/// does not travel as a JSON array of numbers.
const PATH_HEADER: &str = "oxbow-path";

/// Writes the raw request body to the file named in the `oxbow-path` header.
#[tauri::command]
pub async fn write_diagram_image(request: Request<'_>) -> Result<(), CommandError> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(unreadable("the image did not arrive as bytes").into());
    };
    let path = destination(&request)?;
    Ok(write_image(&path, bytes)?)
}

fn destination(request: &Request<'_>) -> Result<PathBuf, SqlFileError> {
    let header = request
        .headers()
        .get(PATH_HEADER)
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| unreadable("the destination is missing"))?;
    let path = percent_decode_str(header)
        .decode_utf8()
        .map_err(|_| unreadable("the destination is not UTF-8"))?;
    Ok(PathBuf::from(path.as_ref()))
}

fn unreadable(reason: &str) -> SqlFileError {
    SqlFileError::SqlFileIo {
        source: Error::new(ErrorKind::InvalidInput, reason.to_owned()),
    }
}
