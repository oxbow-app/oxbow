use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

/// What tells one version of a file from another: its modification time and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileStamp {
    /// Milliseconds since the Unix epoch; 0 when the file system keeps no time.
    pub modified_ms: u64,
    pub size: u64,
}

/// A `.sql` file as read: its text and the stamp it had.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SqlFile {
    pub text: String,
    pub stamp: FileStamp,
}

/// Why a `.sql` file could not be read or written. The OS error stays in the log; the frontend gets the
/// kind.
#[derive(Debug, thiserror::Error, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SqlFileError {
    /// The file is not there any more.
    #[error("the file does not exist")]
    SqlFileMissing,
    /// The file is not UTF-8 text.
    #[error("the file is not UTF-8 text")]
    SqlFileNotText,
    /// The file changed on disk since it was read or written here; it was not overwritten.
    #[error("the file changed on disk")]
    SqlFileChanged,
    /// The file system refused the read or write (permissions, a folder in the way, a full disk).
    #[error("could not access the file")]
    SqlFileIo {
        #[serde(skip)]
        #[source]
        source: std::io::Error,
    },
}

impl From<std::io::Error> for SqlFileError {
    fn from(source: std::io::Error) -> Self {
        if source.kind() == ErrorKind::NotFound {
            return Self::SqlFileMissing;
        }
        Self::SqlFileIo { source }
    }
}

/// Reads the file at `path` as text.
pub fn read_file(path: &Path) -> Result<SqlFile, SqlFileError> {
    let bytes = fs::read(path)?;
    let stamp = stamp_of(path)?;
    let text = String::from_utf8(bytes).map_err(|_| SqlFileError::SqlFileNotText)?;
    Ok(SqlFile { text, stamp })
}

/// Writes `text` to `path` and returns the new stamp. With `expected`, refuses to write over a file whose
/// stamp is no longer that one (another program changed it), or that is gone; without it (Save As), any
/// file there is replaced.
pub fn write_file(
    path: &Path,
    text: &str,
    expected: Option<FileStamp>,
) -> Result<FileStamp, SqlFileError> {
    if let Some(expected) = expected {
        let current = file_stamp(path)?;
        if current != Some(expected) {
            return Err(SqlFileError::SqlFileChanged);
        }
    }
    fs::write(path, text)?;
    stamp_of(path)
}

/// The stamp of the file at `path`; `None` when there is no file there.
pub fn file_stamp(path: &Path) -> Result<Option<FileStamp>, SqlFileError> {
    match stamp_of(path) {
        Ok(stamp) => Ok(Some(stamp)),
        Err(SqlFileError::SqlFileMissing) => Ok(None),
        Err(error) => Err(error),
    }
}

fn stamp_of(path: &Path) -> Result<FileStamp, SqlFileError> {
    let metadata = fs::metadata(path)?;
    let modified_ms = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        });
    Ok(FileStamp {
        modified_ms,
        size: metadata.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_written_file_reads_back_with_the_same_stamp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("report.sql");

        let stamp = write_file(&path, "SELECT 'é';", None).unwrap();
        let file = read_file(&path).unwrap();

        assert_eq!(file.text, "SELECT 'é';");
        assert_eq!(file.stamp, stamp);
    }

    #[test]
    fn saving_over_a_file_that_changed_on_disk_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("report.sql");
        let stamp = write_file(&path, "SELECT 1;", None).unwrap();
        fs::write(&path, "SELECT 22;").unwrap();

        let error = write_file(&path, "SELECT 3;", Some(stamp)).unwrap_err();

        assert!(matches!(error, SqlFileError::SqlFileChanged));
        assert_eq!(fs::read_to_string(&path).unwrap(), "SELECT 22;");
    }

    #[test]
    fn saving_with_the_current_stamp_writes_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("report.sql");
        let stamp = write_file(&path, "SELECT 1;", None).unwrap();

        write_file(&path, "SELECT 2;", Some(stamp)).unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "SELECT 2;");
    }

    #[test]
    fn saving_a_file_that_was_deleted_is_refused_as_changed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("report.sql");
        let stamp = write_file(&path, "SELECT 1;", None).unwrap();
        fs::remove_file(&path).unwrap();

        let error = write_file(&path, "SELECT 2;", Some(stamp)).unwrap_err();

        assert!(matches!(error, SqlFileError::SqlFileChanged));
    }

    #[test]
    fn a_missing_file_has_no_stamp_and_cannot_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gone.sql");

        assert_eq!(file_stamp(&path).unwrap(), None);
        assert!(matches!(
            read_file(&path).unwrap_err(),
            SqlFileError::SqlFileMissing
        ));
    }

    #[test]
    fn a_file_that_is_not_utf8_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("latin1.sql");
        fs::write(&path, [0x53, 0xE9, 0xFF]).unwrap();

        assert!(matches!(
            read_file(&path).unwrap_err(),
            SqlFileError::SqlFileNotText
        ));
    }
}
