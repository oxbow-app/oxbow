//! Backup and Restore: a backup of a database into a file, and a script run into an empty or new database.
//! Both run on a connection of their own, opened like the window's session, so the window stays usable and
//! `stop_backup_job` can stop them.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use crate::backup::{
    BackupCatalog, BackupContents, BackupError, BackupProgress, BackupRecord, BackupServiceError,
    RestoreProgress, RunningJobs, backup_folder_name, restore_script, write_backup,
};
use crate::commands::CommandError;
use crate::domain::{BackupScope, ConnectionConfig, NotExported};
use crate::history::commands::now_ms;
use crate::mcp::McpHost;
use crate::state::AppState;

/// The folder backups go to unless the user picks another, inside the user's Documents.
const BACKUPS_FOLDER: &str = "Oxbow Backups";

/// What the backup commands share, managed by Tauri.
pub struct BackupHost {
    pub catalog: BackupCatalog,
    pub jobs: RunningJobs,
}

impl BackupHost {
    /// `catalog_path` is the file that remembers the backups made.
    pub fn new(catalog_path: PathBuf) -> Self {
        Self {
            catalog: BackupCatalog::new(catalog_path),
            jobs: RunningJobs::default(),
        }
    }
}

/// What a finished backup reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub database: String,
    pub tables: usize,
    pub rows: u64,
    pub not_exported: Vec<NotExported>,
}

/// What a finished restore reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSummary {
    /// The database the script ran into.
    pub database: String,
    pub statements: u64,
}

/// Where the session's connection keeps its backups by default: `Documents/Oxbow Backups/<connection>`.
/// The folder is not created until a backup is written there.
#[tauri::command]
pub async fn default_backup_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
) -> Result<PathBuf, CommandError> {
    let config = state.sessions.pool.connection_config(&session_id)?;
    let documents = app.path().document_dir().map_err(|error| {
        CommandError::from(BackupError::BackupWriteFailed {
            message: error.to_string(),
        })
    })?;
    Ok(documents
        .join(BACKUPS_FOLDER)
        .join(backup_folder_name(&config.name)))
}

/// The schemas of `database` (the session's own when `None`), for choosing one to back up. Reads them on
/// a connection of its own, since PostgreSQL shows a database's schemas only from inside it.
#[tauri::command]
pub async fn list_backup_schemas(
    state: State<'_, AppState>,
    session_id: String,
    database: Option<String>,
) -> Result<Vec<String>, CommandError> {
    let side = state
        .sessions
        .pool
        .connect_like(&session_id, database.as_deref())
        .await?;
    let tree = side.session.schema().await?;
    Ok(tree.schemas.into_iter().map(|schema| schema.name).collect())
}

/// Backs up `database` (the session's own when `None`), or only its `schema`, into `folder/file_name`,
/// sending progress to `on_event`. `created` is the local date and time for the file's header. The backup
/// is remembered for Restore. `stop_backup_job` with `job_id` stops it and leaves no file.
#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "a Tauri command takes its arguments one by one"
)]
pub async fn backup_database(
    state: State<'_, AppState>,
    host: State<'_, BackupHost>,
    session_id: String,
    job_id: String,
    database: Option<String>,
    schema: Option<String>,
    folder: PathBuf,
    file_name: String,
    created: String,
    on_event: Channel<BackupProgress>,
) -> Result<BackupSummary, CommandError> {
    let destination = destination(&folder, &file_name)?;
    // Registered before connecting, so Stop works while the connection opens.
    let job = host.jobs.start(&job_id);
    let side = state
        .sessions
        .pool
        .connect_like(&session_id, database.as_deref())
        .await?;
    job.attach(std::sync::Arc::clone(&side.session));
    let progress = |progress| {
        // A closed channel only means nobody watches the progress; the backup goes on.
        if let Err(error) = on_event.send(progress) {
            log::debug!("backup channel closed: {error}");
        }
    };
    let scope = BackupScope { schema };
    let BackupContents {
        database,
        tables,
        rows,
        not_exported,
    } = write_backup(
        &*side.session,
        &scope,
        &destination,
        &created,
        job.cancelled(),
        &progress,
    )
    .await?;

    let size_bytes = std::fs::metadata(&destination)
        .map(|metadata| metadata.len())
        .unwrap_or_default();
    let record = BackupRecord {
        connection_id: side.config.id,
        path: destination.clone(),
        database: database.clone(),
        schema: scope.schema,
        created_at_ms: now_ms(),
        size_bytes,
    };
    if let Err(error) = host.catalog.record(record) {
        // The backup is on disk and the user can still pick the file by hand.
        log::warn!("the backup was written but not remembered: {error}");
    }
    Ok(BackupSummary {
        path: destination,
        size_bytes,
        database,
        tables,
        rows,
        not_exported,
    })
}

/// The backups Oxbow made of the session's connection that are still on disk, newest first.
#[tauri::command]
pub async fn list_backups(
    state: State<'_, AppState>,
    host: State<'_, BackupHost>,
    session_id: String,
) -> Result<Vec<BackupRecord>, CommandError> {
    let config = state.sessions.pool.connection_config(&session_id)?;
    Ok(host.catalog.list(&config.id)?)
}

/// Runs the script at `path` (`.sql`, or gzip of it) into `database`: a new one when `create_database`,
/// otherwise an existing one (the session's own when `None`) that must be empty. A read-only connection
/// refuses, and a protected one needs the database's name typed in `confirmation`. Progress goes to
/// `on_event`; `stop_backup_job` with `job_id` stops it.
#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "a Tauri command takes its arguments one by one"
)]
pub async fn restore_backup(
    state: State<'_, AppState>,
    host: State<'_, BackupHost>,
    mcp: State<'_, McpHost>,
    session_id: String,
    job_id: String,
    path: PathBuf,
    database: Option<String>,
    create_database: bool,
    confirmation: Option<String>,
    on_event: Channel<RestoreProgress>,
) -> Result<RestoreSummary, CommandError> {
    let config = state.sessions.pool.connection_config(&session_id)?;
    if config.read_only {
        return Err(BackupError::RestoreIntoReadOnly.into());
    }
    let target = target_name(&config, database.as_deref());
    let protected = mcp
        .server
        .service()
        .access()
        .settings()
        .is_protected(&config.id);
    if protected && confirmation.as_deref() != Some(target.as_str()) {
        return Err(BackupError::RestoreNotConfirmed { database: target }.into());
    }

    let job = host.jobs.start(&job_id);
    if create_database {
        let server = state.sessions.pool.connect_like(&session_id, None).await?;
        server.session.create_database(&target).await?;
    }
    let side = state
        .sessions
        .pool
        .connect_like(&session_id, database.as_deref())
        .await?;
    job.attach(std::sync::Arc::clone(&side.session));
    let relations = side.session.relation_count().await?;
    if relations > 0 {
        return Err(BackupError::RestoreIntoNotEmpty {
            database: target,
            relations,
        }
        .into());
    }
    let progress = |progress| {
        if let Err(error) = on_event.send(progress) {
            log::debug!("restore channel closed: {error}");
        }
    };
    let statements = restore_script(
        &*side.session,
        side.engine,
        &path,
        job.cancelled(),
        &progress,
    )
    .await?;
    Ok(RestoreSummary {
        database: target,
        statements,
    })
}

/// Stops the backup or restore `job_id`: before its next statement, and the one running now. One that
/// already ended, or an unknown id, is fine.
#[tauri::command]
pub async fn stop_backup_job(
    host: State<'_, BackupHost>,
    job_id: String,
) -> Result<(), CommandError> {
    let Some(session) = host.jobs.stop(&job_id) else {
        return Ok(());
    };
    session
        .cancel()
        .await
        .map_err(|error| BackupServiceError::Driver(error).into())
}

/// Shows the backup at `path` in the file manager (Finder on macOS), or its folder when the file is gone.
#[tauri::command]
pub fn reveal_backup(app: AppHandle, path: PathBuf) -> Result<(), CommandError> {
    use tauri_plugin_opener::OpenerExt as _;
    let target = if path.exists() {
        path
    } else {
        path.parent().map(Path::to_path_buf).unwrap_or(path)
    };
    app.opener().reveal_item_in_dir(target).map_err(|error| {
        BackupError::RestoreFileUnreadable {
            message: error.to_string(),
        }
        .into()
    })
}

/// `folder/file_name`; the name must be a bare file name, so a backup lands in the folder that was chosen.
fn destination(folder: &Path, file_name: &str) -> Result<PathBuf, BackupError> {
    let name = Path::new(file_name);
    if file_name.is_empty() || name.file_name() != Some(name.as_os_str()) {
        return Err(BackupError::BackupWriteFailed {
            message: format!("{file_name} is not a file name"),
        });
    }
    Ok(folder.join(name))
}

/// What the restore's database is called: the one asked for, else the session's own. A SQLite database is
/// its file, known by the file's name.
fn target_name(config: &ConnectionConfig, database: Option<&str>) -> String {
    let own = config.database.as_deref().unwrap_or_default();
    if !config.engine.database_is_file() {
        return database.unwrap_or(own).to_owned();
    }
    Path::new(own).file_name().map_or_else(
        || own.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{EngineKind, TlsMode};

    fn config(engine: EngineKind, database: &str) -> ConnectionConfig {
        ConnectionConfig {
            id: "c".into(),
            name: "C".into(),
            engine,
            host: "localhost".into(),
            port: 1,
            user: "u".into(),
            database: Some(database.into()),
            tls: TlsMode::Prefer,
            ca_file: None,
            client_certificate: None,
            secret_ref: None,
            ssh: None,
            query_timeout_seconds: None,
            read_only: false,
        }
    }

    #[test]
    fn a_backup_lands_in_the_chosen_folder_only() {
        assert_eq!(
            destination(Path::new("/b"), "a.sql.gz").unwrap(),
            Path::new("/b/a.sql.gz")
        );
        assert!(destination(Path::new("/b"), "../a.sql.gz").is_err());
        assert!(destination(Path::new("/b"), "x/a.sql.gz").is_err());
        assert!(destination(Path::new("/b"), "").is_err());
    }

    #[test]
    fn the_restore_database_is_the_one_asked_for_or_the_sessions_own() {
        let postgres = config(EngineKind::Postgres, "shop");

        assert_eq!(target_name(&postgres, Some("copy")), "copy");
        assert_eq!(target_name(&postgres, None), "shop");
    }

    #[test]
    fn a_sqlite_database_is_known_by_its_file_name() {
        let sqlite = config(EngineKind::Sqlite, "/data/shop.sqlite");

        assert_eq!(target_name(&sqlite, None), "shop.sqlite");
    }
}
