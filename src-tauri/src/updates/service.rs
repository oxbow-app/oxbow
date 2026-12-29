use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use tauri::{AppHandle, Runtime};
use tauri_plugin_updater::{Update, UpdaterExt};

use super::{UpdateError, UpdatePreferences, UpdatePreferencesStore};

/// A newer version than the running one, as the frontend shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableUpdate {
    pub version: String,
    pub current_version: String,
    /// The release notes from `latest.json`, if it has any.
    pub notes: Option<String>,
}

impl From<&Update> for AvailableUpdate {
    fn from(update: &Update) -> Self {
        Self {
            version: update.version.clone(),
            current_version: update.current_version.clone(),
            notes: update.body.clone().filter(|notes| !notes.trim().is_empty()),
        }
    }
}

/// How far a download is, sent as the bytes arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub downloaded: u64,
    /// `None` when the server did not say how big the package is.
    pub total: Option<u64>,
}

/// The update found by the last check, and its package once downloaded.
#[derive(Default)]
enum Pending {
    #[default]
    None,
    Found(Update),
    Downloaded(Update, Vec<u8>),
}

/// Finds, downloads and installs new versions, one step per call, so the frontend asks the user between
/// them. The pending update is kept here between calls; the lock is never held across an `await`.
pub struct UpdateService {
    preferences: UpdatePreferencesStore,
    pending: Mutex<Pending>,
}

impl UpdateService {
    pub fn new(preferences: UpdatePreferencesStore) -> Self {
        Self {
            preferences,
            pending: Mutex::new(Pending::None),
        }
    }

    pub fn preferences(&self) -> UpdatePreferences {
        self.preferences.get()
    }

    pub fn set_preferences(&self, preferences: UpdatePreferences) -> Result<(), UpdateError> {
        self.preferences.set(preferences)
    }

    /// Asks the releases server for a newer version. A package already downloaded for the same version is
    /// kept, so checking again does not download it twice.
    pub async fn check<R: Runtime>(
        &self,
        app: &AppHandle<R>,
    ) -> Result<Option<AvailableUpdate>, UpdateError> {
        let updater = app.updater().map_err(|error| {
            log::error!("could not set up the updater: {error}");
            UpdateError::UpdateCheckFailed
        })?;
        let found = updater.check().await.map_err(|error| {
            log::warn!("could not check for updates: {error}");
            UpdateError::UpdateCheckFailed
        })?;
        let mut pending = self.lock_pending();
        let Some(update) = found else {
            *pending = Pending::None;
            return Ok(None);
        };
        let available = AvailableUpdate::from(&update);
        let downloaded_already =
            matches!(&*pending, Pending::Downloaded(kept, _) if kept.version == update.version);
        if !downloaded_already {
            *pending = Pending::Found(update);
        }
        Ok(Some(available))
    }

    /// Downloads the update the last check found and verifies its signature. Done already: nothing to do.
    pub async fn download(
        &self,
        mut on_progress: impl FnMut(DownloadProgress),
    ) -> Result<(), UpdateError> {
        let update = match std::mem::take(&mut *self.lock_pending()) {
            Pending::Found(update) => update,
            downloaded @ Pending::Downloaded(..) => {
                *self.lock_pending() = downloaded;
                return Ok(());
            }
            Pending::None => return Err(UpdateError::NoUpdatePending),
        };
        let mut downloaded = 0_u64;
        let result = update
            .download(
                |chunk, total| {
                    downloaded += chunk as u64;
                    on_progress(DownloadProgress { downloaded, total });
                },
                || {},
            )
            .await;
        match result {
            Ok(bytes) => {
                *self.lock_pending() = Pending::Downloaded(update, bytes);
                Ok(())
            }
            Err(error) => {
                *self.lock_pending() = Pending::Found(update);
                Err(download_error(&error))
            }
        }
    }

    /// Replaces the installed app with the downloaded version. The caller restarts the app afterwards; until
    /// then the old version keeps running. On failure the package stays, so installing can be tried again.
    pub async fn install(&self) -> Result<(), UpdateError> {
        let (update, bytes) = match std::mem::take(&mut *self.lock_pending()) {
            Pending::Downloaded(update, bytes) => (update, bytes),
            other => {
                *self.lock_pending() = other;
                return Err(UpdateError::NoUpdatePending);
            }
        };
        // Moving the app bundle aside and the new one into place is file system work: off the async runtime.
        let installed = tauri::async_runtime::spawn_blocking(move || {
            let result = update.install(&bytes);
            (update, bytes, result)
        })
        .await;
        let (update, bytes, result) = installed.map_err(|error| {
            log::error!("the update install task failed: {error}");
            UpdateError::UpdateInstallFailed
        })?;
        result.map_err(|error| {
            log::error!("could not install the update: {error}");
            *self.lock_pending() = Pending::Downloaded(update, bytes);
            UpdateError::UpdateInstallFailed
        })
    }

    /// The pending update is replaced whole on every step, so a poisoned lock is safe to take.
    fn lock_pending(&self) -> MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn download_error(error: &tauri_plugin_updater::Error) -> UpdateError {
    use tauri_plugin_updater::Error;
    match error {
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) => {
            log::error!("the update's signature does not match: {error}");
            UpdateError::UpdateNotSigned
        }
        _ => {
            log::warn!("could not download the update: {error}");
            UpdateError::UpdateDownloadFailed
        }
    }
}
