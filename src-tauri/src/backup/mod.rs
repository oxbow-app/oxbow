//! Backup and Restore without the engines' own dump tools.
//!
//! A backup is one gzip file of plain SQL in the engine's dialect: the driver plans it from a consistent
//! snapshot (`drivers::BackupSource`), [`write_backup`] writes the plan and streams each table's rows into
//! it. A restore ([`restore_script`]) runs any such script, Oxbow's or not, statement by statement into an
//! empty database, in one transaction where the engine can undo schema changes. [`BackupCatalog`]
//! remembers the backups made, per connection. No driver types, and no SQL of any engine.

mod applied;
mod catalog;
pub mod commands;
mod error;
mod file;
#[cfg(test)]
mod fixtures;
mod folder_name;
mod jobs;
mod restore;
mod rows_sink;
mod script_file;
mod write;

pub use catalog::{BackupCatalog, BackupRecord};
pub use error::{BackupError, BackupServiceError};
pub use file::BackupFile;
pub use folder_name::backup_folder_name;
pub use jobs::{RunningJob, RunningJobs};
pub use restore::{RestoreProgress, restore_script};
pub use rows_sink::RowsSink;
pub use script_file::ScriptFile;
pub use write::{BackupContents, BackupProgress, write_backup};
