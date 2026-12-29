use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::BackupError;

const FORMAT_VERSION: u32 = 1;

/// A backup Oxbow made, as Restore lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRecord {
    pub connection_id: String,
    pub path: PathBuf,
    pub database: String,
    /// The one schema it covers, or `None` for the whole database.
    #[serde(default)]
    pub schema: Option<String>,
    /// When it was made, in milliseconds since the Unix epoch.
    pub created_at_ms: u64,
    pub size_bytes: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct FileContents {
    version: u32,
    backups: Vec<BackupRecord>,
}

/// The backups Oxbow remembers making, in one JSON file. It only points at files: a backup the user
/// moved or deleted drops out of the list, and deleting the list loses no backup.
pub struct BackupCatalog {
    path: PathBuf,
    write_lock: Mutex<()>,
}

impl BackupCatalog {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            write_lock: Mutex::new(()),
        }
    }

    /// The backups of `connection_id` whose file is still there, newest first, each with the size the file
    /// has now.
    pub fn list(&self, connection_id: &str) -> Result<Vec<BackupRecord>, BackupError> {
        let mut backups: Vec<BackupRecord> = self
            .read_all()?
            .into_iter()
            .filter(|backup| backup.connection_id == connection_id)
            .filter_map(|backup| {
                let size_bytes = std::fs::metadata(&backup.path).ok()?.len();
                Some(BackupRecord {
                    size_bytes,
                    ..backup
                })
            })
            .collect();
        backups.sort_by_key(|backup| std::cmp::Reverse(backup.created_at_ms));
        Ok(backups)
    }

    /// Remembers `backup`, in place of an older one at the same path, and forgets the ones whose file is
    /// gone.
    pub fn record(&self, backup: BackupRecord) -> Result<(), BackupError> {
        let _guard = self.lock_writes();
        let mut backups: Vec<BackupRecord> = self
            .read_all()?
            .into_iter()
            .filter(|known| known.path != backup.path && known.path.is_file())
            .collect();
        backups.push(backup);
        self.write(backups)
    }

    /// A list that cannot be read is treated as empty rather than standing in the way of a backup or a
    /// restore: it holds nothing that is not on disk as a file.
    fn read_all(&self) -> Result<Vec<BackupRecord>, BackupError> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(list_failed(error)),
        };
        match serde_json::from_slice::<FileContents>(&bytes) {
            Ok(contents) if contents.version <= FORMAT_VERSION => Ok(contents.backups),
            Ok(_) | Err(_) => {
                log::warn!("the list of backups is not readable; starting a new one");
                Ok(Vec::new())
            }
        }
    }

    /// The lock guards no data, only the file, so a poisoned lock is safe to take.
    fn lock_writes(&self) -> MutexGuard<'_, ()> {
        self.write_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes a temp file next to the target and renames it over, so a crash never leaves half a file.
    fn write(&self, backups: Vec<BackupRecord>) -> Result<(), BackupError> {
        let dir = match self.path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };
        std::fs::create_dir_all(dir).map_err(list_failed)?;
        let contents = FileContents {
            version: FORMAT_VERSION,
            backups,
        };
        let json = serde_json::to_vec_pretty(&contents).map_err(list_failed)?;
        let mut temp = NamedTempFile::new_in(dir).map_err(list_failed)?;
        temp.write_all(&json).map_err(list_failed)?;
        temp.as_file().sync_all().map_err(list_failed)?;
        temp.persist(&self.path)
            .map_err(|error| list_failed(error.error))?;
        Ok(())
    }
}

fn list_failed(error: impl std::fmt::Display) -> BackupError {
    BackupError::BackupListFailed {
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backup(
        dir: &tempfile::TempDir,
        connection_id: &str,
        name: &str,
        created_at_ms: u64,
    ) -> BackupRecord {
        let path = dir.path().join(name);
        std::fs::write(&path, b"12345").unwrap();
        BackupRecord {
            connection_id: connection_id.to_owned(),
            path,
            database: "shop".to_owned(),
            schema: None,
            created_at_ms,
            size_bytes: 1,
        }
    }

    #[test]
    fn a_connections_backups_are_listed_newest_first_with_their_size_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = BackupCatalog::new(dir.path().join("backups.json"));
        catalog.record(backup(&dir, "a", "old.sql.gz", 1)).unwrap();
        catalog.record(backup(&dir, "a", "new.sql.gz", 2)).unwrap();
        catalog
            .record(backup(&dir, "b", "other.sql.gz", 3))
            .unwrap();

        let listed = catalog.list("a").unwrap();

        let names: Vec<_> = listed
            .iter()
            .map(|backup| {
                backup
                    .path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names, ["new.sql.gz", "old.sql.gz"]);
        assert_eq!(listed[0].size_bytes, 5);
    }

    #[test]
    fn a_backup_whose_file_is_gone_is_not_listed() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = BackupCatalog::new(dir.path().join("backups.json"));
        let gone = backup(&dir, "a", "gone.sql.gz", 1);
        catalog.record(gone.clone()).unwrap();
        std::fs::remove_file(&gone.path).unwrap();

        assert_eq!(catalog.list("a").unwrap(), []);
    }

    #[test]
    fn a_backup_written_over_another_replaces_it() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = BackupCatalog::new(dir.path().join("backups.json"));
        catalog.record(backup(&dir, "a", "same.sql.gz", 1)).unwrap();
        catalog.record(backup(&dir, "a", "same.sql.gz", 2)).unwrap();

        let listed = catalog.list("a").unwrap();

        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].created_at_ms, 2);
    }

    #[test]
    fn a_list_that_cannot_be_read_starts_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backups.json");
        std::fs::write(&path, b"not json").unwrap();
        let catalog = BackupCatalog::new(&path);

        assert_eq!(catalog.list("a").unwrap(), []);
        catalog.record(backup(&dir, "a", "a.sql.gz", 1)).unwrap();
        assert_eq!(catalog.list("a").unwrap().len(), 1);
    }
}
