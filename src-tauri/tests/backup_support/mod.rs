//! Shared by the backup integration tests: backing a database up into a file, restoring a file into
//! another, and reading both back to compare them.

use std::io::Read;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use flate2::read::GzDecoder;
use oxbow_lib::backup::{BackupContents, BackupServiceError, restore_script, write_backup};
use oxbow_lib::domain::{BackupPlan, BackupScope, EngineKind, Row};
use oxbow_lib::drivers::Session;
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::sql::split_statements;

pub async fn run(session: &dyn Session, sql: &str) {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
}

pub async fn run_script(session: &dyn Session, engine: EngineKind, script: &str) {
    for span in split_statements(engine, script) {
        run(session, span.text(script)).await;
    }
}

/// Every row `sql` returns.
pub async fn rows(session: &dyn Session, sql: &str) -> Vec<Row> {
    let sink = RecordingSink::default();
    session
        .execute(sql, &[], &sink)
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
    sink.events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect()
}

/// Backs up `scope` of the session's database into `path`.
pub async fn backup(session: &dyn Session, scope: &BackupScope, path: &Path) -> BackupContents {
    write_backup(
        session,
        scope,
        path,
        "2026-11-10 14:32:05",
        &AtomicBool::new(false),
        &|_| {},
    )
    .await
    .unwrap_or_else(|error| panic!("the backup failed: {error:?}"))
}

/// Runs the script at `path` into the session's database.
pub async fn restore(
    session: &dyn Session,
    engine: EngineKind,
    path: &Path,
) -> Result<u64, BackupServiceError> {
    restore_script(session, engine, path, &AtomicBool::new(false), &|_| {}).await
}

/// The plan a backup of the session's database would follow: the statements that recreate it.
pub async fn plan(session: &dyn Session, scope: &BackupScope) -> BackupPlan {
    session.begin_backup().await.expect("the snapshot opens");
    let plan = session.backup_plan(scope).await;
    session.end_backup().await.expect("the snapshot closes");
    plan.unwrap_or_else(|error| panic!("the plan failed: {error:?}"))
}

/// Each table of `plan` with its rows as the backup would write them, sorted, so two databases compare
/// whatever order their rows come back in.
pub async fn table_rows(session: &dyn Session, scope: &BackupScope) -> Vec<(String, Vec<Row>)> {
    session.begin_backup().await.expect("the snapshot opens");
    let plan = session.backup_plan(scope).await.expect("the plan is read");
    let mut tables = Vec::new();
    for table in &plan.tables {
        let mut table_rows = rows(session, &table.select).await;
        table_rows.sort_by_key(|row| format!("{row:?}"));
        tables.push((table.name.clone(), table_rows));
    }
    session.end_backup().await.expect("the snapshot closes");
    tables
}

/// The SQL text inside a backup file.
pub fn read_backup(path: &Path) -> String {
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).expect("the backup exists"))
        .read_to_string(&mut text)
        .expect("the backup is gzip of UTF-8 text");
    text
}
