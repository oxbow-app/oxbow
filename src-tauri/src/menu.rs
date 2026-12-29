//! The native menu: the menu bar on macOS, and on Windows and Linux a popup the frontend opens from its ≡
//! button (there is no menu bar in a window without a title bar). Items that act on the workspace (tabs,
//! running statements, the grid) only emit [`MENU_ACTION_EVENT`] with their id; the frontend decides what each
//! one does. Everything else is a predefined item (Edit commands go through the responder chain on macOS, so
//! copy and paste work in the webview).
//!
//! Settings… opens its own window here in Rust; it never reaches the frontend.
//!
//! Quit is not the predefined item, which would end the app at once: it goes to the frontend like the others,
//! so unsaved grid edits are asked about and queries saved before the frontend calls `quit_app`. On Windows and
//! Linux it is Exit, as those systems name it.

use tauri::menu::{Menu, MenuBuilder, MenuEvent, MenuItem, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Emitter, LogicalPosition, Manager, Runtime, Window, WindowEvent};

use crate::settings_window;

/// The event the frontend listens to; its payload is one of the action ids below.
pub const MENU_ACTION_EVENT: &str = "menu-action";

/// The workspace window's label (Tauri's default for the window in `tauri.conf.json`).
pub const MAIN_WINDOW: &str = "main";

/// Menu items forwarded to the frontend: id, title and accelerator.
const NEW_TAB: (&str, &str, &str) = ("newTab", "New Tab", "CmdOrCtrl+T");
const CLOSE_TAB: (&str, &str, &str) = ("closeTab", "Close Tab", "CmdOrCtrl+W");
/// Finds a table, view, routine, saved query or open tab of the connection by name.
const OPEN_ANYTHING: (&str, &str, &str) = ("openAnything", "Open Anything…", "CmdOrCtrl+P");
/// Opens a `.sql` file in a tab tied to it.
const OPEN_FILE: (&str, &str, &str) = ("openFile", "Open…", "CmdOrCtrl+O");
/// Writes a file tab to its file; a saved query is saved at once instead of waiting for the autosave.
const SAVE: (&str, &str, &str) = ("save", "Save", "CmdOrCtrl+S");
/// Writes the query tab to a new `.sql` file and ties the tab to it.
const SAVE_AS: (&str, &str, &str) = ("saveAs", "Save As…", "Shift+CmdOrCtrl+S");
const RUN: (&str, &str, &str) = ("run", "Run Statement", "CmdOrCtrl+Enter");
const RUN_ALL: (&str, &str, &str) = ("runAll", "Run All", "Shift+CmdOrCtrl+Enter");
/// The plan of the statement under the cursor; it runs nothing.
const EXPLAIN: (&str, &str, &str) = ("explain", "Explain", "CmdOrCtrl+E");
const STOP: (&str, &str, &str) = ("stop", "Stop", "CmdOrCtrl+Period");
const TRANSPOSE: (&str, &str, &str) = ("transpose", "Transpose", "Ctrl+Cmd+T");
/// Windows and Linux have no ⌘ to pair with Ctrl.
const TRANSPOSE_POPUP: (&str, &str, &str) = (TRANSPOSE.0, TRANSPOSE.1, "Ctrl+Shift+T");
/// Shows the active table tab's structure in place of its rows, or its rows again.
const TABLE_STRUCTURE: (&str, &str, &str) =
    ("toggleStructure", "Table Structure", "Alt+CmdOrCtrl+S");
const AGENT_ACTIVITY: (&str, &str, &str) =
    ("openAgentActivity", "Agent Activity", "Alt+CmdOrCtrl+A");
/// Looks for a value in every table of the connection, in the Search Data tab.
const SEARCH_DATA: (&str, &str, &str) = ("searchData", "Search Data…", "Shift+CmdOrCtrl+F");
/// The connection items have no shortcut but Search Data…: the frontend checks whether a connection is open.
const BACK_UP: (&str, &str) = ("backUp", "Back Up…");
const RESTORE: (&str, &str) = ("restore", "Restore…");
/// The server's tabs; the frontend ignores them on an engine without a server, such as SQLite.
const PROCESSES: (&str, &str) = ("openProcesses", "Processes");
const USERS: (&str, &str) = ("openUsers", "Users");
const DISCONNECT: (&str, &str) = ("disconnect", "Disconnect");
/// The zoom items act on every window: the frontend keeps one zoom level for all of them.
const ACTUAL_SIZE: (&str, &str, &str) = ("actualSize", "Actual Size", "CmdOrCtrl+0");
const ZOOM_IN: (&str, &str, &str) = ("zoomIn", "Zoom In", "CmdOrCtrl+=");
const ZOOM_OUT: (&str, &str, &str) = ("zoomOut", "Zoom Out", "CmdOrCtrl+-");
const QUIT: (&str, &str, &str) = ("quit", "Quit Oxbow", "CmdOrCtrl+Q");
/// Quit as Windows and Linux name it. Alt+F4 is the system's own: it closes the window, which quits the same way.
const EXIT: (&str, &str, &str) = (QUIT.0, "Exit", "Alt+F4");
/// The frontend shows the answer in the main window; no shortcut, like other macOS apps.
const CHECK_FOR_UPDATES: (&str, &str) = ("checkForUpdates", "Check for Updates…");
const KEYBOARD_SHORTCUTS: (&str, &str, &str) = (
    "openKeyboardShortcuts",
    "Keyboard Shortcuts",
    "Shift+CmdOrCtrl+H",
);
/// Opens the Settings window; handled in Rust, so it is not one of [`ACTIONS`].
const SETTINGS: (&str, &str, &str) = ("settings", "Settings…", "CmdOrCtrl+Comma");

const ACTIONS: [&str; 25] = [
    CHECK_FOR_UPDATES.0,
    KEYBOARD_SHORTCUTS.0,
    NEW_TAB.0,
    OPEN_ANYTHING.0,
    OPEN_FILE.0,
    SAVE.0,
    SAVE_AS.0,
    CLOSE_TAB.0,
    RUN.0,
    RUN_ALL.0,
    EXPLAIN.0,
    STOP.0,
    TRANSPOSE.0,
    TABLE_STRUCTURE.0,
    AGENT_ACTIVITY.0,
    SEARCH_DATA.0,
    BACK_UP.0,
    RESTORE.0,
    PROCESSES.0,
    USERS.0,
    DISCONNECT.0,
    ACTUAL_SIZE.0,
    ZOOM_IN.0,
    ZOOM_OUT.0,
    QUIT.0,
];

/// Builds the macOS menu bar: Oxbow, File, Edit, Connection, Query, View, Window and Help.
#[cfg(target_os = "macos")]
pub fn build<R: Runtime, M: Manager<R>>(manager: &M) -> tauri::Result<Menu<R>> {
    let app = SubmenuBuilder::new(manager, "Oxbow")
        .about(None)
        .item(&MenuItemBuilder::with_id(CHECK_FOR_UPDATES.0, CHECK_FOR_UPDATES.1).build(manager)?)
        .separator()
        .item(&action(manager, SETTINGS)?)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .item(&action(manager, QUIT)?)
        .build()?;
    let file = SubmenuBuilder::new(manager, "File")
        .item(&action(manager, NEW_TAB)?)
        .item(&action(manager, OPEN_FILE)?)
        .item(&action(manager, OPEN_ANYTHING)?)
        .separator()
        .item(&action(manager, SAVE)?)
        .item(&action(manager, SAVE_AS)?)
        .separator()
        .item(&action(manager, CLOSE_TAB)?)
        .build()?;
    let edit = SubmenuBuilder::new(manager, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let connection = SubmenuBuilder::new(manager, "Connection")
        .item(&action(manager, SEARCH_DATA)?)
        .separator()
        .item(&plain(manager, BACK_UP)?)
        .item(&plain(manager, RESTORE)?)
        .separator()
        .item(&plain(manager, PROCESSES)?)
        .item(&plain(manager, USERS)?)
        .separator()
        .item(&plain(manager, DISCONNECT)?)
        .build()?;
    let query = SubmenuBuilder::new(manager, "Query")
        .item(&action(manager, RUN)?)
        .item(&action(manager, RUN_ALL)?)
        .item(&action(manager, EXPLAIN)?)
        .separator()
        .item(&action(manager, STOP)?)
        .build()?;
    let view = SubmenuBuilder::new(manager, "View")
        .item(&action(manager, TRANSPOSE)?)
        .item(&action(manager, TABLE_STRUCTURE)?)
        .item(&action(manager, AGENT_ACTIVITY)?)
        .separator()
        .item(&action(manager, ACTUAL_SIZE)?)
        .item(&action(manager, ZOOM_IN)?)
        .item(&action(manager, ZOOM_OUT)?)
        .separator()
        .fullscreen()
        .build()?;
    let window = SubmenuBuilder::new(manager, "Window")
        .minimize()
        .maximize()
        .separator()
        .bring_all_to_front()
        .build()?;
    let help = SubmenuBuilder::new(manager, "Help")
        .item(&action(manager, KEYBOARD_SHORTCUTS)?)
        .build()?;
    MenuBuilder::new(manager)
        .items(&[
            &app,
            &file,
            &edit,
            &connection,
            &query,
            &view,
            &window,
            &help,
        ])
        .build()
}

/// Builds the ≡ menu on Windows and Linux: File, Edit, Connection, Query, View and Help,
/// followed by Settings… as a direct entry. Exit stays in File and Check for Updates… in Help. No Window
/// menu: the window's own buttons minimize and maximize it. Workspace actions follow the frontend snapshot.
fn build_popup<R: Runtime, M: Manager<R>>(
    manager: &M,
    enabled_actions: &[String],
) -> tauri::Result<Menu<R>> {
    let workspace_action = |item: (&str, &str, &str)| {
        MenuItemBuilder::with_id(item.0, item.1)
            .accelerator(item.2)
            .enabled(enabled_actions.iter().any(|id| id == item.0))
            .build(manager)
    };
    let connection_action = |(id, text): (&str, &str)| {
        MenuItemBuilder::with_id(id, text)
            .enabled(enabled_actions.iter().any(|enabled| enabled == id))
            .build(manager)
    };
    let file = SubmenuBuilder::new(manager, "File")
        .item(&workspace_action(NEW_TAB)?)
        .item(&workspace_action(OPEN_FILE)?)
        .item(&workspace_action(OPEN_ANYTHING)?)
        .separator()
        .item(&workspace_action(SAVE)?)
        .item(&workspace_action(SAVE_AS)?)
        .separator()
        .item(&workspace_action(CLOSE_TAB)?)
        .separator()
        .item(&action(manager, EXIT)?)
        .build()?;
    let edit = SubmenuBuilder::new(manager, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let connection = SubmenuBuilder::new(manager, "Connection")
        .item(&workspace_action(SEARCH_DATA)?)
        .separator()
        .item(&connection_action(BACK_UP)?)
        .item(&connection_action(RESTORE)?)
        .separator()
        .item(&connection_action(PROCESSES)?)
        .item(&connection_action(USERS)?)
        .separator()
        .item(&connection_action(DISCONNECT)?)
        .build()?;
    let query = SubmenuBuilder::new(manager, "Query")
        .item(&workspace_action(RUN)?)
        .item(&workspace_action(RUN_ALL)?)
        .item(&workspace_action(EXPLAIN)?)
        .separator()
        .item(&workspace_action(STOP)?)
        .build()?;
    let view = SubmenuBuilder::new(manager, "View")
        .item(&workspace_action(TRANSPOSE_POPUP)?)
        .item(&workspace_action(TABLE_STRUCTURE)?)
        .item(&workspace_action(AGENT_ACTIVITY)?)
        .separator()
        .item(&workspace_action(ACTUAL_SIZE)?)
        .item(&workspace_action(ZOOM_IN)?)
        .item(&workspace_action(ZOOM_OUT)?)
        .build()?;
    let help = SubmenuBuilder::new(manager, "Help")
        .item(&action(manager, KEYBOARD_SHORTCUTS)?)
        .item(&MenuItemBuilder::with_id(CHECK_FOR_UPDATES.0, CHECK_FOR_UPDATES.1).build(manager)?)
        .build()?;
    MenuBuilder::new(manager)
        .items(&[&file, &edit, &connection, &query, &view, &help])
        .separator()
        .item(&action(manager, SETTINGS)?)
        .build()
}

/// Opens the ≡ menu at `position` (logical pixels from the window's top left), under the frontend's button.
/// Its accelerators only label the items: a popup registers none, so the frontend handles those keys itself.
pub fn popup<R: Runtime>(
    window: &Window<R>,
    position: LogicalPosition<f64>,
    enabled_actions: &[String],
) -> tauri::Result<()> {
    let menu = build_popup(window, enabled_actions)?;
    window.popup_menu_at(&menu, position)
}

/// Forwards a click on one of the workspace items to the frontend; predefined items never reach here.
pub fn forward<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    let id = event.id().as_ref();
    if id == SETTINGS.0 {
        settings_window::open(app);
        return;
    }
    let Some(action) = ACTIONS.into_iter().find(|action| *action == id) else {
        return;
    };
    emit(app, action);
}

/// Closing the main window (its red button) quits through the frontend too, instead of ending the app at once.
/// Other windows, such as Settings, just close.
pub fn quit_on_close<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    if window.label() != MAIN_WINDOW {
        return;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        emit(window.app_handle(), QUIT.0);
    }
}

fn emit<R: Runtime>(app: &AppHandle<R>, action: &str) {
    if let Err(error) = app.emit_to(MAIN_WINDOW, MENU_ACTION_EVENT, action) {
        log::error!("could not send the menu action {action} to the window: {error}");
    }
}

fn action<R: Runtime, M: Manager<R>>(
    manager: &M,
    (id, text, accelerator): (&str, &str, &str),
) -> tauri::Result<MenuItem<R>> {
    MenuItemBuilder::with_id(id, text)
        .accelerator(accelerator)
        .build(manager)
}

/// A forwarded item without a shortcut.
#[cfg(target_os = "macos")]
fn plain<R: Runtime, M: Manager<R>>(
    manager: &M,
    (id, text): (&str, &str),
) -> tauri::Result<MenuItem<R>> {
    MenuItemBuilder::with_id(id, text).build(manager)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_forwarded_action_has_a_distinct_id() {
        let mut ids = ACTIONS.to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), ACTIONS.len());
    }
}
