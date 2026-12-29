//! The Settings window: its own window, like macOS apps, opened from Oxbow > Settings… (⌘,). It loads the same
//! frontend at `/settings`, which renders the settings panes instead of the workspace.

use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

/// The window's label; the capability in `capabilities/default.json` lists it.
const LABEL: &str = "settings";

/// Tells an open Settings window which pane to show; the payload is the pane's name.
pub const SETTINGS_PANE_EVENT: &str = "settings-pane";

/// The panes the window has, by the name the frontend uses.
const PANES: [&str; 2] = ["general", "mcp"];

/// Focuses the Settings window, or opens it when it is not open yet.
pub fn open<R: Runtime>(app: &AppHandle<R>) {
    open_at(app, None);
}

/// Focuses the Settings window on `pane` (any pane it knows; others keep the current one), or opens it there.
pub fn open_at<R: Runtime>(app: &AppHandle<R>, pane: Option<&str>) {
    let pane = pane.filter(|pane| PANES.contains(pane));
    if let Some(window) = app.get_webview_window(LABEL) {
        if let Some(pane) = pane
            && let Err(error) = window.emit_to(LABEL, SETTINGS_PANE_EVENT, pane)
        {
            log::error!("could not switch the Settings pane: {error}");
        }
        if let Err(error) = window.set_focus() {
            log::error!("could not focus the Settings window: {error}");
        }
        return;
    }
    let url = match pane {
        Some(pane) => format!("settings?pane={pane}"),
        None => "settings".to_owned(),
    };
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(url.into()))
        .title("Settings")
        .inner_size(880.0, 620.0)
        .min_inner_size(720.0, 480.0);
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(tauri::LogicalPosition::new(14.0, 19.0));
    // No title bar on Windows and Linux either: the page draws its close button. Settings only closes.
    #[cfg(not(target_os = "macos"))]
    let builder = builder
        .decorations(false)
        .minimizable(false)
        .maximizable(false);
    if let Err(error) = builder.build() {
        log::error!("could not open the Settings window: {error}");
    }
}
