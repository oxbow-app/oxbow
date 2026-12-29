//! New versions of Oxbow. Whether to look for them is a preference of its own (`updates.json` in the app config
//! dir); finding, downloading and installing them is Tauri's updater plugin, which reads `latest.json` from the
//! releases repository and checks every package against the public key in `tauri.conf.json` before installing
//! it. Nothing is downloaded or installed until the user asks.

pub mod commands;
mod error;
mod preferences;
mod service;

pub use error::UpdateError;
pub use preferences::{PREFERENCES_FILE, UpdatePreferences, UpdatePreferencesStore};
pub use service::{AvailableUpdate, DownloadProgress, UpdateService};
