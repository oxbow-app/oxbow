//! The app itself.

use tauri::{AppHandle, LogicalPosition, Runtime, Window};

/// Ends the app. The frontend calls it once it has asked about unsaved grid edits and saved the queries
/// (the Quit menu item and the window's close button only reach the frontend; see `menu`).
#[tauri::command]
pub fn quit_app<R: Runtime>(app: AppHandle<R>) {
    app.exit(0);
}

/// Opens Settings on `pane` (`general`, `mcp`), or brings it to the front there when it is open. Async because
/// it may create a window: on Windows, a synchronous command that does deadlocks WebView2, and the new window
/// stays blank.
#[tauri::command]
pub async fn open_settings<R: Runtime>(app: AppHandle<R>, pane: Option<String>) {
    crate::settings_window::open_at(&app, pane.as_deref());
}

/// Opens the app menu under the ≡ button on Windows and Linux, at `x`, `y` in logical pixels from the window's
/// top left. Its choices arrive like the macOS menu bar's (`menu::forward`).
#[tauri::command]
pub fn open_app_menu<R: Runtime>(window: Window<R>, x: f64, y: f64, enabled_actions: Vec<String>) {
    if let Err(error) = crate::menu::popup(&window, LogicalPosition::new(x, y), &enabled_actions) {
        log::error!("could not open the app menu: {error}");
    }
}
