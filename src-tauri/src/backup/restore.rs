//! Restoring a script into the database a session is connected to, statement by statement.
//!
//! The file is read and split in pieces, so its size does not matter. Where the engine rolls schema changes
//! back (PostgreSQL, SQLite) the whole restore is one transaction and a failure or a Stop leaves nothing
//! behind; where it cannot (MySQL) the error says what had already run.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::domain::{ColumnMeta, DriverError, EngineKind, Row};
use crate::drivers::{BatchSink, Session, SinkFlow};
use crate::sql::{ScriptStream, named_words};

use super::applied::{Applied, excerpt};
use super::{BackupError, BackupServiceError, ScriptFile};

/// Progress goes out at most this often.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

/// The UTF-8 byte order mark some editors put at the start of a file.
const BYTE_ORDER_MARK: [u8; 3] = [0xef, 0xbb, 0xbf];

/// How far a running restore is: bytes of the file read (compressed bytes, for gzip) and statements run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreProgress {
    pub bytes_read: u64,
    pub bytes_total: u64,
    pub statements: u64,
}

/// What stopped a restore before its end.
enum Interrupt {
    Stopped,
    Failed {
        statement: u64,
        excerpt: String,
        error: DriverError,
    },
    File(BackupError),
}

/// Takes whatever rows a statement returns (`SELECT setval(...)`) and keeps none.
struct DiscardSink;

impl BatchSink for DiscardSink {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, _rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        Ok(SinkFlow::Continue)
    }
}

/// The statements of one restore as they run.
struct Run<'a> {
    session: &'a dyn Session,
    engine: EngineKind,
    /// The restore is one transaction of its own, so the script's own transaction statements are skipped.
    atomic: bool,
    cancelled: &'a AtomicBool,
    statements: u64,
    applied: Applied,
}

impl Run<'_> {
    async fn statement(&mut self, statement: &str) -> Result<(), Interrupt> {
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(Interrupt::Stopped);
        }
        if self.atomic && ends_or_starts_transaction(self.engine, statement) {
            return Ok(());
        }
        match self.session.execute(statement, &[], &DiscardSink).await {
            Ok(_) => {
                self.statements += 1;
                self.applied.record(statement);
                Ok(())
            }
            Err(DriverError::Cancelled) => Err(Interrupt::Stopped),
            Err(error) => Err(Interrupt::Failed {
                statement: self.statements + 1,
                excerpt: excerpt(statement),
                error,
            }),
        }
    }
}

/// `BEGIN`, `START TRANSACTION`, `COMMIT`, `END`, `ROLLBACK` and `ABORT`: a script that commits halfway
/// would end the restore's transaction and make the rest impossible to undo.
fn ends_or_starts_transaction(engine: EngineKind, statement: &str) -> bool {
    let words = named_words(engine, statement);
    let Some(first) = words.first() else {
        return false;
    };
    let is = |word: &str| first.eq_ignore_ascii_case(word);
    is("begin")
        || is("commit")
        || is("end")
        || is("rollback")
            && !words
                .get(1)
                .is_some_and(|word| word.eq_ignore_ascii_case("to"))
        || is("abort")
        || is("start")
            && words
                .get(1)
                .is_some_and(|word| word.eq_ignore_ascii_case("transaction"))
}

/// Runs the script at `path` on `session`, whose database must be the one to restore into, and returns
/// how many statements ran. `cancelled` is checked before each statement; `cancel` on the session stops
/// the one running. The caller owns `session` for the whole call.
pub async fn restore_script(
    session: &dyn Session,
    engine: EngineKind,
    path: &Path,
    cancelled: &AtomicBool,
    progress: &(dyn Fn(RestoreProgress) + Send + Sync),
) -> Result<u64, BackupServiceError> {
    let path = path.to_owned();
    let file = blocking(move || ScriptFile::open(&path)).await?;
    let atomic = session.restores_atomically();
    session.begin_restore().await?;
    let mut run = Run {
        session,
        engine,
        atomic,
        cancelled,
        statements: 0,
        applied: Applied::default(),
    };
    let interrupt = match run_script(&mut run, file, progress).await {
        Ok(()) => match session.finish_restore(true).await {
            Ok(()) => return Ok(run.statements),
            Err(error) => Interrupt::Failed {
                statement: run.statements,
                excerpt: "COMMIT".to_owned(),
                error,
            },
        },
        Err(interrupt) => interrupt,
    };
    if let Err(error) = session.finish_restore(false).await {
        // The connection is dropped by the caller, which ends an open transaction just the same.
        log::warn!("could not end the restore cleanly: {error}");
    }
    let applied = if atomic {
        Vec::new()
    } else {
        run.applied.into_lines()
    };
    Err(match interrupt {
        Interrupt::Stopped => BackupError::RestoreStopped {
            rolled_back: atomic,
            applied,
        },
        Interrupt::Failed {
            statement,
            excerpt,
            error,
        } => BackupError::RestoreFailed {
            statement,
            excerpt,
            error,
            rolled_back: atomic,
            applied,
        },
        Interrupt::File(error) => error,
    }
    .into())
}

/// Reads the file piece by piece and runs every statement that ends inside what was read so far.
async fn run_script(
    run: &mut Run<'_>,
    mut file: ScriptFile,
    progress: &(dyn Fn(RestoreProgress) + Send + Sync),
) -> Result<(), Interrupt> {
    let mut stream = ScriptStream::new(run.engine);
    let mut pending: Vec<u8> = Vec::new();
    let mut first = true;
    let mut last_progress = Instant::now();
    loop {
        let (returned, piece) = read_piece(file).await;
        file = returned;
        let piece = piece.map_err(Interrupt::File)?;
        let ended = piece.is_empty();
        pending.extend(piece);
        if first && pending.starts_with(&BYTE_ORDER_MARK) {
            pending.drain(..BYTE_ORDER_MARK.len());
        }
        first = false;

        // Cut at a line break: it is never inside a character, and a `DELIMITER` line stays whole.
        let cut = match pending.iter().rposition(|byte| *byte == b'\n') {
            _ if ended => pending.len(),
            Some(line_break) => line_break + 1,
            None => {
                file.grow_pieces();
                continue;
            }
        };
        let text = std::str::from_utf8(&pending[..cut])
            .map_err(|_| Interrupt::File(BackupError::RestoreFileNotText))?;
        let (spans, rest) = stream.terminated(text);
        for span in &spans {
            run.statement(span.text(text)).await?;
        }
        if ended {
            let tail = &text[rest..];
            if let Some(span) = stream.last(tail) {
                run.statement(span.text(tail)).await?;
            }
            report(run, &file, progress);
            return Ok(());
        }
        if spans.is_empty() {
            file.grow_pieces();
        }
        pending.drain(..rest);
        if last_progress.elapsed() >= PROGRESS_INTERVAL {
            last_progress = Instant::now();
            report(run, &file, progress);
        }
    }
}

fn report(run: &Run<'_>, file: &ScriptFile, progress: &(dyn Fn(RestoreProgress) + Send + Sync)) {
    let (bytes_read, bytes_total) = file.progress();
    progress(RestoreProgress {
        bytes_read,
        bytes_total,
        statements: run.statements,
    });
}

/// The next piece, read on the blocking pool; the file comes back with it.
async fn read_piece(mut file: ScriptFile) -> (ScriptFile, Result<Vec<u8>, BackupError>) {
    let joined = tokio::task::spawn_blocking(move || {
        let piece = file.next_piece();
        (file, piece)
    })
    .await;
    joined.unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, BackupError> + Send + 'static,
) -> Result<T, BackupError> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::fake::FakeSession;

    fn script(dir: &tempfile::TempDir, text: &str) -> std::path::PathBuf {
        let path = dir.path().join("a.sql");
        std::fs::write(&path, text).unwrap();
        path
    }

    async fn restore(session: &FakeSession, path: &Path) -> Result<u64, BackupServiceError> {
        restore_script(
            session,
            EngineKind::Postgres,
            path,
            &AtomicBool::new(false),
            &|_| {},
        )
        .await
    }

    #[tokio::test]
    async fn every_statement_runs_in_order_and_the_last_needs_no_terminator() {
        let dir = tempfile::tempdir().unwrap();
        let path = script(
            &dir,
            "\u{feff}CREATE TABLE a (id int);\nINSERT INTO a VALUES (1);\nINSERT INTO a VALUES (2)",
        );
        let session = FakeSession::with_rows(0, 1);

        let statements = restore(&session, &path).await.unwrap();

        assert_eq!(statements, 3);
        assert_eq!(
            session.executed(),
            [
                "CREATE TABLE a (id int)",
                "INSERT INTO a VALUES (1)",
                "INSERT INTO a VALUES (2)"
            ]
        );
    }

    #[tokio::test]
    async fn the_scripts_own_transaction_statements_are_skipped_where_the_restore_is_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = script(
            &dir,
            "BEGIN;\nCREATE TABLE a (id int);\nCOMMIT;\nROLLBACK TO SAVEPOINT s;\n",
        );
        let session = FakeSession::with_rows(0, 1);

        restore(&session, &path).await.unwrap();

        assert_eq!(
            session.executed(),
            ["CREATE TABLE a (id int)", "ROLLBACK TO SAVEPOINT s"]
        );
    }

    #[tokio::test]
    async fn a_failing_statement_is_reported_with_its_number() {
        let dir = tempfile::tempdir().unwrap();
        let path = script(&dir, "CREATE TABLE a (id int);\nCREATE TABLE b (id int);\n");
        let session = FakeSession::with_rows(0, 1).failing_on("TABLE b");

        let error = restore(&session, &path).await.unwrap_err();

        let BackupServiceError::Backup(BackupError::RestoreFailed {
            statement,
            excerpt,
            rolled_back,
            applied,
            ..
        }) = error
        else {
            panic!("{error:?}");
        };
        assert_eq!((statement, excerpt.as_str()), (2, "CREATE TABLE b"));
        assert!(rolled_back);
        assert!(applied.is_empty());
    }

    #[tokio::test]
    async fn a_stop_before_a_statement_runs_nothing_more() {
        let dir = tempfile::tempdir().unwrap();
        let path = script(&dir, "CREATE TABLE a (id int);\n");
        let session = FakeSession::with_rows(0, 1);

        let error = restore_script(
            &session,
            EngineKind::Postgres,
            &path,
            &AtomicBool::new(true),
            &|_| {},
        )
        .await
        .unwrap_err();

        assert!(matches!(
            error,
            BackupServiceError::Backup(BackupError::RestoreStopped { .. })
        ));
        assert!(session.executed().is_empty());
    }

    #[tokio::test]
    async fn a_file_that_is_not_text_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.sql");
        std::fs::write(&path, [b'S', 0xff, 0xfe, b'\n']).unwrap();
        let session = FakeSession::with_rows(0, 1);

        let error = restore(&session, &path).await.unwrap_err();

        assert!(matches!(
            error,
            BackupServiceError::Backup(BackupError::RestoreFileNotText)
        ));
    }
}
