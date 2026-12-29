//! The driver traits behind Backup and Restore.

use async_trait::async_trait;

use crate::domain::{BackupPlan, BackupScope, DriverError};

/// Reads a database as the SQL that recreates it.
///
/// A trait of its own: the plan needs far more of the catalog than the sidebar or the Structure tab, in the
/// order a restore must run it, and all of it from one frozen moment. The rows themselves are read with
/// [`super::QueryExecutor`], one `SELECT` of the plan at a time.
#[async_trait]
pub trait BackupSource: Send + Sync {
    /// Freezes what the backup reads: until [`BackupSource::end_backup`], the plan and every table's rows
    /// come from this moment, whatever other sessions commit meanwhile. PostgreSQL and MySQL open a
    /// read-only snapshot transaction; SQLite copies the file with its backup API and reads the copy. The
    /// session must be used for nothing else in between.
    async fn begin_backup(&self) -> Result<(), DriverError>;

    /// The statements that recreate `scope` and the `SELECT` of each table, as of
    /// [`BackupSource::begin_backup`].
    async fn backup_plan(&self, scope: &BackupScope) -> Result<BackupPlan, DriverError>;

    /// Lets the snapshot go. Safe after a failure or a cancelled statement.
    async fn end_backup(&self) -> Result<(), DriverError>;
}

/// What restoring a script into the session's database needs from the engine.
///
/// A trait of its own: whether a failed restore leaves nothing behind is the engine's doing, not the
/// script's, and so is what makes a database new or empty.
#[async_trait]
pub trait RestoreTarget: Send + Sync {
    /// Creates an empty database named `name` on the server. An engine whose connection is one database
    /// (a SQLite file) answers with a [`DriverError::Query`] that says so.
    async fn create_database(&self, name: &str) -> Result<(), DriverError>;

    /// How many tables and views the session's database holds, system ones aside: zero is what Restore
    /// calls empty.
    async fn relation_count(&self) -> Result<u64, DriverError>;

    /// Whether a restore that fails or is stopped leaves the database as it was: `true` where schema
    /// changes roll back with the transaction (PostgreSQL, SQLite), `false` where each one commits on its
    /// own (MySQL).
    fn restores_atomically(&self) -> bool;

    /// Prepares the session for the script's statements: opens the transaction on an atomic engine, and
    /// turns off the checks a script cannot satisfy halfway through (foreign keys between tables that are
    /// not all there yet).
    async fn begin_restore(&self) -> Result<(), DriverError>;

    /// Ends what [`RestoreTarget::begin_restore`] started: commits when `keep`, rolls back otherwise (on
    /// an atomic engine), and puts the session's checks back.
    async fn finish_restore(&self, keep: bool) -> Result<(), DriverError>;
}
