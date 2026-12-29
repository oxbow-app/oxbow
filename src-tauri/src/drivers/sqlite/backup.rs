//! `BackupSource` and `RestoreTarget` for SQLite.
//!
//! A backup first copies the database with SQLite's online backup API into a temporary file, attaches the
//! copy and reads everything from it: the copy is one consistent moment even while other programs write to
//! the original, and reading it holds no lock on the original. The statements are the ones SQLite keeps in
//! `sqlite_schema`, in the `.dump` order of its command-line shell: tables, rows, then indexes, views and
//! triggers. A restore is one transaction: SQLite rolls schema changes back with it.

use std::path::Path;
use std::sync::PoisonError;
use std::time::Duration;

use async_trait::async_trait;
use rusqlite::Connection;
use rusqlite::backup::Backup;

use crate::domain::{
    BackupPlan, BackupScope, BackupStatement, BackupTable, DriverError, NotExported,
};
use crate::drivers::{BackupSource, RestoreTarget};

use super::errors::driver_error;
use super::session::SqliteSession;

/// The name the copy is attached under.
const SNAPSHOT: &str = "oxbow_backup";

/// Pages copied per step of the backup API; between steps other connections may use the original.
const PAGES_PER_STEP: std::ffi::c_int = 4096;

#[async_trait]
impl BackupSource for SqliteSession {
    async fn begin_backup(&self) -> Result<(), DriverError> {
        let snapshot = std::sync::Arc::clone(&self.snapshot);
        self.with_connection(move |connection| {
            let dir = tempfile::tempdir().map_err(|error| DriverError::Query {
                message: format!("could not create a temporary copy of the database: {error}"),
                code: None,
            })?;
            let path = dir.path().join("snapshot.sqlite");
            let mut copy = Connection::open(&path).map_err(driver_error)?;
            Backup::new(connection, &mut copy)
                .and_then(|backup| backup.run_to_completion(PAGES_PER_STEP, Duration::ZERO, None))
                .map_err(driver_error)?;
            drop(copy);
            connection
                .execute(
                    &format!("ATTACH DATABASE ?1 AS {SNAPSHOT}"),
                    [path.to_string_lossy().as_ref()],
                )
                .map_err(driver_error)?;
            *snapshot.lock().unwrap_or_else(PoisonError::into_inner) = Some(dir);
            Ok(())
        })
        .await
    }

    async fn backup_plan(&self, _scope: &BackupScope) -> Result<BackupPlan, DriverError> {
        let database = Path::new(&self.path).file_name().map_or_else(
            || self.path.clone(),
            |name| name.to_string_lossy().into_owned(),
        );
        self.with_connection(move |connection| plan(connection, database).map_err(driver_error))
            .await
    }

    async fn end_backup(&self) -> Result<(), DriverError> {
        let snapshot = std::sync::Arc::clone(&self.snapshot);
        self.with_connection(move |connection| {
            let dir = snapshot
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            if dir.is_none() {
                return Ok(());
            }
            // The copy is deleted when `dir` drops, detached or not.
            connection
                .execute_batch(&format!("DETACH DATABASE {SNAPSHOT}"))
                .map_err(driver_error)
        })
        .await
    }
}

fn plan(connection: &Connection, database: String) -> rusqlite::Result<BackupPlan> {
    let version: String = connection.query_row("SELECT sqlite_version()", [], |row| row.get(0))?;
    let mut before_data = Vec::new();
    for pragma in ["user_version", "application_id"] {
        let value: i64 =
            connection.query_row(&format!("PRAGMA {SNAPSHOT}.{pragma}"), [], |row| row.get(0))?;
        if value != 0 {
            before_data.push(BackupStatement::plain(format!("PRAGMA {pragma} = {value}")));
        }
    }

    let mut tables = Vec::new();
    let mut not_exported = Vec::new();
    // `pragma_table_list` tells a virtual table and the shadow tables it keeps its data in from ordinary
    // tables; `sqlite_schema` has the statement and the creation order.
    let mut listed = connection.prepare(&format!(
        "SELECT s.name, s.sql, l.type FROM {SNAPSHOT}.sqlite_schema s \
         JOIN pragma_table_list l ON l.schema = '{SNAPSHOT}' AND l.name = s.name \
         WHERE s.type = 'table' AND s.name NOT LIKE 'sqlite_%' AND s.sql IS NOT NULL ORDER BY s.rowid"
    ))?;
    let listed = listed.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    for table in listed {
        let (name, sql, kind) = table?;
        match kind.as_str() {
            "virtual" => not_exported.push(NotExported::new(
                "virtual table",
                name,
                "its rows are kept by the module that provides it",
            )),
            "shadow" => {}
            _ => {
                before_data.push(BackupStatement::plain(sql));
                tables.extend(table_rows(connection, &name)?);
            }
        }
    }

    let mut after_data = sequence_values(connection)?;
    let mut rest = connection.prepare(&format!(
        "SELECT sql FROM {SNAPSHOT}.sqlite_schema \
         WHERE type IN ('index', 'view', 'trigger') AND sql IS NOT NULL \
         ORDER BY CASE type WHEN 'index' THEN 0 WHEN 'view' THEN 1 ELSE 2 END, rowid"
    ))?;
    for sql in rest.query_map([], |row| row.get::<_, String>(0))? {
        after_data.push(BackupStatement::plain(sql?));
    }

    Ok(BackupPlan {
        server: format!("SQLite {version}"),
        database,
        // As the shell's `.dump`: foreign keys are checked per statement, and tables arrive in creation
        // order, not in the order their keys need. One transaction makes the file all or nothing there too.
        preamble: vec![
            "PRAGMA foreign_keys = OFF".to_owned(),
            "BEGIN TRANSACTION".to_owned(),
        ],
        before_data,
        tables,
        after_data,
        closing: vec!["COMMIT".to_owned()],
        not_exported,
    })
}

/// How a table's rows are read and written back: SQLite's own `quote()` writes each value as a literal of
/// the type it is stored as (a value's type is its own, not its column's). Generated columns are left out.
fn table_rows(connection: &Connection, table: &str) -> rusqlite::Result<Option<BackupTable>> {
    let mut columns = connection
        .prepare("SELECT name FROM pragma_table_xinfo(?1, ?2) WHERE hidden = 0 ORDER BY cid")?;
    let columns: Vec<String> = columns
        .query_map([table, SNAPSHOT], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<_>>()?;
    if columns.is_empty() {
        return Ok(None);
    }
    let names: Vec<String> = columns.iter().map(|name| quote_identifier(name)).collect();
    let literals: Vec<String> = names.iter().map(|name| format!("quote({name})")).collect();
    let quoted = quote_identifier(table);
    Ok(Some(BackupTable {
        name: table.to_owned(),
        select: format!("SELECT {} FROM {SNAPSHOT}.{quoted}", literals.join(", ")),
        insert: format!("INSERT INTO {quoted} ({}) VALUES", names.join(", ")),
    }))
}

/// Where each `AUTOINCREMENT` table's numbering stands. Inserting the rows already wrote the highest
/// rowid there, which can be lower than the last number handed out, so the rows are replaced.
fn sequence_values(connection: &Connection) -> rusqlite::Result<Vec<BackupStatement>> {
    let exists: bool = connection.query_row(
        &format!(
            "SELECT count(*) > 0 FROM {SNAPSHOT}.sqlite_schema WHERE name = 'sqlite_sequence'"
        ),
        [],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(Vec::new());
    }
    let mut rows = connection.prepare(&format!(
        "SELECT '(' || quote(name) || ', ' || quote(seq) || ')' FROM {SNAPSHOT}.sqlite_sequence ORDER BY name"
    ))?;
    let rows: Vec<String> = rows
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<_>>()?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    Ok(vec![
        BackupStatement::plain("DELETE FROM sqlite_sequence"),
        BackupStatement::plain(format!(
            "INSERT INTO sqlite_sequence (name, seq) VALUES {}",
            rows.join(", ")
        )),
    ])
}

fn quote_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

#[async_trait]
impl RestoreTarget for SqliteSession {
    async fn create_database(&self, _name: &str) -> Result<(), DriverError> {
        Err(DriverError::Query {
            message: "a SQLite connection is one file, so there is no other database to create"
                .into(),
            code: None,
        })
    }

    async fn relation_count(&self) -> Result<u64, DriverError> {
        self.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT count(*) FROM sqlite_schema \
                     WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite_%'",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .map(|count| u64::try_from(count).unwrap_or_default())
                .map_err(driver_error)
        })
        .await
    }

    fn restores_atomically(&self) -> bool {
        true
    }

    /// Foreign keys go off first: the setting cannot change inside a transaction.
    async fn begin_restore(&self) -> Result<(), DriverError> {
        self.with_connection(|connection| {
            connection
                .execute_batch("PRAGMA foreign_keys = OFF; BEGIN IMMEDIATE;")
                .map_err(driver_error)
        })
        .await
    }

    async fn finish_restore(&self, keep: bool) -> Result<(), DriverError> {
        self.with_connection(move |connection| {
            let ended = if connection.is_autocommit() {
                // A script that ended the transaction itself left nothing to end.
                Ok(())
            } else if keep {
                connection.execute_batch("COMMIT")
            } else {
                connection.execute_batch("ROLLBACK")
            };
            let checked = connection.execute_batch("PRAGMA foreign_keys = ON");
            ended.and(checked).map_err(driver_error)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identifier_is_quoted_whatever_it_holds() {
        assert_eq!(quote_identifier("odd\"name"), "\"odd\"\"name\"");
    }
}
