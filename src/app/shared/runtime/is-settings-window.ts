/**
 * Whether this webview is the Settings window, which Rust opens at `/settings` (`settings_window.rs`). That window
 * renders the settings panes and skips the workspace's startup work (menu actions, reopening tabs, autosave).
 */
export function isSettingsWindow(): boolean {
  return location.pathname.startsWith('/settings');
}
