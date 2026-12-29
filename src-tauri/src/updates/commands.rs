//! New versions of Oxbow: the General tab of Settings (whether to look for them) and the notice in the main
//! window (check, download, install and restart).

use tauri::ipc::Channel;
use tauri::{AppHandle, Runtime, State};

use crate::updates::{AvailableUpdate, DownloadProgress, UpdatePreferences, UpdateService};

use crate::commands::CommandError;

#[tauri::command]
pub fn update_preferences(updates: State<'_, UpdateService>) -> UpdatePreferences {
    updates.preferences()
}

#[tauri::command]
pub fn set_check_for_updates(
    updates: State<'_, UpdateService>,
    enabled: bool,
) -> Result<UpdatePreferences, CommandError> {
    let preferences = UpdatePreferences {
        check_automatically: enabled,
    };
    updates.set_preferences(preferences)?;
    Ok(preferences)
}

/// `None` when the running version is the newest.
#[tauri::command]
pub async fn check_for_update<R: Runtime>(
    app: AppHandle<R>,
    updates: State<'_, UpdateService>,
) -> Result<Option<AvailableUpdate>, CommandError> {
    Ok(updates.check(&app).await?)
}

#[tauri::command]
pub async fn download_update(
    updates: State<'_, UpdateService>,
    on_progress: Channel<DownloadProgress>,
) -> Result<(), CommandError> {
    updates
        .download(|progress| {
            // The window closed: the download still finishes, only nobody watches it.
            let _ = on_progress.send(progress);
        })
        .await?;
    Ok(())
}

/// Installs the downloaded version and restarts into it, so it only returns on failure. The frontend calls
/// it after asking about unsaved edits and saving the queries, as Quit does.
#[tauri::command]
pub async fn install_update<R: Runtime>(
    app: AppHandle<R>,
    updates: State<'_, UpdateService>,
) -> Result<(), CommandError> {
    updates.install().await?;
    app.restart();
}
