use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::UpdateError;

/// Name of the update preferences file, inside the app config dir.
pub const PREFERENCES_FILE: &str = "updates.json";

/// Version written to new files; bump it and migrate on read when the format changes.
const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePreferences {
    /// Look for a new version when Oxbow starts and once a day while it runs. The only time Oxbow talks to
    /// anything but the user's databases, so it can be turned off.
    #[serde(default = "check_by_default")]
    pub check_automatically: bool,
}

impl Default for UpdatePreferences {
    fn default() -> Self {
        Self {
            check_automatically: check_by_default(),
        }
    }
}

fn check_by_default() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
struct FileContents {
    version: u32,
    #[serde(flatten)]
    preferences: UpdatePreferences,
}

/// The update preferences file. A missing, unreadable or newer file reads as the defaults: a preference is
/// not worth keeping the app from starting, and the bad file stays until the next save replaces it.
pub struct UpdatePreferencesStore {
    path: PathBuf,
    write_lock: Mutex<()>,
}

impl UpdatePreferencesStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            write_lock: Mutex::new(()),
        }
    }

    pub fn get(&self) -> UpdatePreferences {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return UpdatePreferences::default();
            }
            Err(error) => {
                log::error!("could not read the update preferences, using the defaults: {error}");
                return UpdatePreferences::default();
            }
        };
        match serde_json::from_slice::<FileContents>(&bytes) {
            Ok(contents) if contents.version <= FORMAT_VERSION => contents.preferences,
            Ok(contents) => {
                log::error!(
                    "the update preferences have an unsupported version ({}), using the defaults",
                    contents.version
                );
                UpdatePreferences::default()
            }
            Err(error) => {
                log::error!("the update preferences are corrupt, using the defaults: {error}");
                UpdatePreferences::default()
            }
        }
    }

    /// Writes a uniquely named temp file next to the target, then renames it over, so a crash never leaves
    /// half a file.
    pub fn set(&self, preferences: UpdatePreferences) -> Result<(), UpdateError> {
        let _guard = self.lock_writes();
        let dir = match self.path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };
        std::fs::create_dir_all(dir)?;
        let contents = FileContents {
            version: FORMAT_VERSION,
            preferences,
        };
        let json = serde_json::to_vec_pretty(&contents).map_err(std::io::Error::other)?;
        // Dropping a `NamedTempFile` (also the one inside a failed `persist`) deletes it.
        let mut temp = NamedTempFile::new_in(dir)?;
        temp.write_all(&json)?;
        temp.as_file().sync_all()?;
        temp.persist(&self.path).map_err(|error| error.error)?;
        Ok(())
    }

    /// The lock guards no data, only the file, so a poisoned lock is safe to take.
    fn lock_writes(&self) -> MutexGuard<'_, ()> {
        self.write_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_in(dir: &tempfile::TempDir) -> UpdatePreferencesStore {
        UpdatePreferencesStore::new(dir.path().join(PREFERENCES_FILE))
    }

    #[test]
    fn a_missing_file_checks_automatically() {
        let dir = tempfile::tempdir().unwrap();

        assert!(store_in(&dir).get().check_automatically);
    }

    #[test]
    fn a_saved_preference_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);

        store
            .set(UpdatePreferences {
                check_automatically: false,
            })
            .unwrap();

        assert!(!store.get().check_automatically);
    }

    #[test]
    fn a_corrupt_file_reads_as_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(PREFERENCES_FILE), "{ not json").unwrap();

        assert_eq!(store_in(&dir).get(), UpdatePreferences::default());
    }

    #[test]
    fn a_file_from_a_newer_version_reads_as_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(PREFERENCES_FILE),
            r#"{ "version": 2, "checkAutomatically": false }"#,
        )
        .unwrap();

        assert_eq!(store_in(&dir).get(), UpdatePreferences::default());
    }

    #[test]
    fn a_file_without_the_field_checks_automatically() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(PREFERENCES_FILE), r#"{ "version": 1 }"#).unwrap();

        assert!(store_in(&dir).get().check_automatically);
    }
}
