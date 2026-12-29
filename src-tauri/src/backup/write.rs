//! Writing a backup: one gzip file of SQL that recreates a database, from one consistent moment.
//!
//! The driver freezes that moment and plans the file ([`BackupSource`](crate::drivers::BackupSource)); this
//! writes the plan down and streams each table's rows between its two halves. The file is plain SQL in the
//! engine's dialect, so the engine's own command-line client restores it too.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

use crate::domain::{BackupPlan, BackupScope, BackupStatement, DriverError, NotExported};
use crate::drivers::Session;

use super::{BackupError, BackupFile, BackupServiceError, RowsSink};

/// What a running backup reports: the table being read and how far along it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupProgress {
    /// The table whose rows are being written.
    pub table: String,
    /// Tables finished before it.
    pub tables_done: usize,
    pub table_count: usize,
    /// Rows written so far, of every table.
    pub rows: u64,
}

/// What a finished backup wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupContents {
    pub database: String,
    pub tables: usize,
    pub rows: u64,
    /// What the database holds that the file does not recreate; also listed at the end of the file.
    pub not_exported: Vec<NotExported>,
}

/// Writes `scope` of the database `session` is connected to into `destination`. `created` is the moment
/// the backup was asked for, as text for the file's header. `cancelled` is checked between tables and
/// batches of rows; `cancel` on the session stops the `SELECT` running. Stopped or failed, no file is left.
///
/// The caller owns `session` for the whole call: the snapshot is session state.
pub async fn write_backup(
    session: &dyn Session,
    scope: &BackupScope,
    destination: &Path,
    created: &str,
    cancelled: &AtomicBool,
    progress: &(dyn Fn(BackupProgress) + Send + Sync),
) -> Result<BackupContents, BackupServiceError> {
    session.begin_backup().await?;
    let outcome = write_snapshot(session, scope, destination, created, cancelled, progress).await;
    if let Err(error) = session.end_backup().await {
        // The backup's outcome stands; the connection is dropped by the caller anyway.
        log::warn!("could not release the backup snapshot: {error}");
    }
    outcome
}

async fn write_snapshot(
    session: &dyn Session,
    scope: &BackupScope,
    destination: &Path,
    created: &str,
    cancelled: &AtomicBool,
    progress: &(dyn Fn(BackupProgress) + Send + Sync),
) -> Result<BackupContents, BackupServiceError> {
    let plan = session.backup_plan(scope).await.map_err(stopped_or)?;
    let mut file = BackupFile::create(destination)?;
    file.write(&header(&plan, scope, created))?;
    for statement in &plan.preamble {
        file.write(&format!("{statement};\n"))?;
    }
    write_statements(&mut file, &plan.before_data)?;

    let mut rows = 0;
    for (index, table) in plan.tables.iter().enumerate() {
        if cancelled.load(Ordering::SeqCst) {
            return Err(BackupError::BackupStopped.into());
        }
        let report = |table_rows: u64| {
            progress(BackupProgress {
                table: table.name.clone(),
                tables_done: index,
                table_count: plan.tables.len(),
                rows: rows + table_rows,
            });
        };
        report(0);
        file.write(&format!("\n-- Rows of {}\n", one_line(&table.name)))?;
        let sink = RowsSink::new(&mut file, &table.name, &table.insert, cancelled, &report);
        let read = session.execute(&table.select, &[], &sink).await;
        let written = sink.finish();
        match read {
            // A closed sink is the sink's own error, returned by `finish`.
            Ok(_) | Err(DriverError::SinkClosed) => {}
            Err(error) => return Err(stopped_or(error)),
        }
        rows += written?;
        if cancelled.load(Ordering::SeqCst) {
            return Err(BackupError::BackupStopped.into());
        }
    }

    write_statements(&mut file, &plan.after_data)?;
    file.write("\n")?;
    for statement in &plan.closing {
        file.write(&format!("{statement};\n"))?;
    }
    file.write(&not_exported_note(&plan.not_exported))?;
    file.finish()?;
    Ok(BackupContents {
        database: plan.database,
        tables: plan.tables.len(),
        rows,
        not_exported: plan.not_exported,
    })
}

/// A statement the user stopped is a stopped backup, not a server error.
fn stopped_or(error: DriverError) -> BackupServiceError {
    match error {
        DriverError::Cancelled => BackupError::BackupStopped.into(),
        other => other.into(),
    }
}

fn header(plan: &BackupPlan, scope: &BackupScope, created: &str) -> String {
    let mut header = format!(
        "-- Oxbow backup\n-- Server: {}\n-- Database: {}\n",
        one_line(&plan.server),
        one_line(&plan.database)
    );
    if let Some(schema) = &scope.schema {
        header.push_str(&format!("-- Schema: {}\n", one_line(schema)));
    }
    header.push_str(&format!(
        "-- Created: {}\n--\n-- Plain SQL: restore it into an empty database with Oxbow or with the \
         server's own command-line client.\n\n",
        one_line(created)
    ));
    header
}

/// Each statement on its own, a blank line apart. One with `;` inside its body goes in a `DELIMITER`
/// section, which the engine's command-line client needs to find where it ends.
fn write_statements(
    file: &mut BackupFile,
    statements: &[BackupStatement],
) -> Result<(), BackupError> {
    for statement in statements {
        let text = if statement.compound {
            format!("\nDELIMITER ;;\n{} ;;\nDELIMITER ;\n", statement.sql)
        } else {
            format!("\n{};\n", statement.sql)
        };
        file.write(&text)?;
    }
    Ok(())
}

/// The comment that ends the file: what was left out and why, or that nothing was.
fn not_exported_note(not_exported: &[NotExported]) -> String {
    if not_exported.is_empty() {
        return "\n-- Not exported: nothing, the backup holds every object.\n".to_owned();
    }
    let mut note = "\n-- Not exported:\n".to_owned();
    for item in not_exported {
        note.push_str(&format!(
            "--   {} {}: {}\n",
            one_line(&item.kind),
            one_line(&item.name),
            one_line(&item.reason)
        ));
    }
    note
}

/// A name inside a `--` comment must not start a new line: what follows it would run as SQL.
fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use flate2::read::GzDecoder;

    use super::*;
    use crate::drivers::fake::FakeSession;

    fn read(path: &Path) -> String {
        let mut text = String::new();
        GzDecoder::new(std::fs::File::open(path).unwrap())
            .read_to_string(&mut text)
            .unwrap();
        text
    }

    #[tokio::test]
    async fn the_file_holds_the_plan_with_the_rows_between_its_halves() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.sql.gz");
        let session = FakeSession::with_rows(3, 2);

        let contents = write_backup(
            &session,
            &BackupScope::default(),
            &path,
            "2026-11-10 14:32:05",
            &AtomicBool::new(false),
            &|_| {},
        )
        .await
        .unwrap();

        assert_eq!((contents.tables, contents.rows), (1, 3));
        let text = read(&path);
        assert!(text.starts_with("-- Oxbow backup\n-- Server: Fake 1.0\n-- Database: app\n"));
        let create = text
            .find("CREATE TABLE people (id int, name text);")
            .unwrap();
        let insert = text
            .find("INSERT INTO people (id, name) VALUES\n(1, row 1),\n(2, row 2),\n(3, row 3);")
            .unwrap();
        assert!(create < insert, "{text}");
        assert!(text.ends_with("-- Not exported: nothing, the backup holds every object.\n"));
    }

    #[tokio::test]
    async fn a_stopped_backup_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.sql.gz");
        let session = FakeSession::with_rows(3, 2);

        let error = write_backup(
            &session,
            &BackupScope::default(),
            &path,
            "now",
            &AtomicBool::new(true),
            &|_| {},
        )
        .await
        .unwrap_err();

        assert!(matches!(
            error,
            BackupServiceError::Backup(BackupError::BackupStopped)
        ));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn what_was_left_out_is_listed_one_per_line() {
        let note = not_exported_note(&[NotExported::new(
            "policy",
            "public.orders.own\nDROP TABLE x",
            "row-level security is not exported",
        )]);

        assert_eq!(
            note,
            "\n-- Not exported:\n--   policy public.orders.own DROP TABLE x: row-level security is not exported\n"
        );
    }

    #[test]
    fn a_statement_with_its_own_semicolons_gets_a_delimiter_section() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.sql.gz");
        let mut file = BackupFile::create(&path).unwrap();

        write_statements(
            &mut file,
            &[
                BackupStatement::plain("CREATE TABLE a (id int)"),
                BackupStatement::compound(
                    "CREATE TRIGGER t BEFORE INSERT ON a FOR EACH ROW BEGIN SET @x = 1; END",
                ),
            ],
        )
        .unwrap();
        file.finish().unwrap();

        assert_eq!(
            read(&path),
            "\nCREATE TABLE a (id int);\n\nDELIMITER ;;\nCREATE TRIGGER t BEFORE INSERT ON a FOR EACH ROW \
             BEGIN SET @x = 1; END ;;\nDELIMITER ;\n"
        );
    }
}
