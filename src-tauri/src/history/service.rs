//! The query history: one JSON object per line in a file inside the app data dir, newest last.

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use tempfile::NamedTempFile;

use crate::history::HistoryEntry;

/// The history keeps this many entries; appending past it drops the oldest.
pub const HISTORY_CAP: usize = 5_000;

/// Why the history file could not be read or written. Messages carry no SQL.
#[derive(Debug, thiserror::Error, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HistoryError {
    /// The file system refused the read or write.
    #[error("could not access the query history file")]
    HistoryIo {
        #[serde(skip)]
        #[source]
        source: std::io::Error,
    },
}

impl From<std::io::Error> for HistoryError {
    fn from(source: std::io::Error) -> Self {
        Self::HistoryIo { source }
    }
}

/// What the lock guards: the number of entries on disk, once known.
#[derive(Debug)]
struct FileState {
    entries: Option<usize>,
}

/// The history file. `append`, `remove` and `clear` hold a lock for their whole read-modify-write, so concurrent
/// calls never lose each other's entries. A line that does not parse is skipped when reading and
/// dropped the next time the file is trimmed. Use one service per file.
#[derive(Debug)]
pub struct HistoryService {
    path: PathBuf,
    cap: usize,
    state: Mutex<FileState>,
}

impl HistoryService {
    /// A history over `path`, capped at [`HISTORY_CAP`] entries. The file is created on the first append.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self::with_cap(path, HISTORY_CAP)
    }

    pub fn with_cap(path: impl Into<PathBuf>, cap: usize) -> Self {
        Self {
            path: path.into(),
            cap,
            state: Mutex::new(FileState { entries: None }),
        }
    }

    /// Adds `entry` at the end, then drops the oldest entries beyond the cap.
    pub fn append(&self, entry: &HistoryEntry) -> Result<(), HistoryError> {
        let mut state = self.lock();
        let known = match state.entries {
            Some(count) => count,
            None => self.read_all()?.len(),
        };
        self.append_line(entry)?;
        let count = known + 1;
        state.entries = Some(count);
        if count > self.cap {
            let mut entries = self.read_all()?;
            let excess = entries.len().saturating_sub(self.cap);
            entries.drain(..excess);
            self.rewrite(&entries)?;
            state.entries = Some(entries.len());
        }
        Ok(())
    }

    /// Entries newest first, at most `limit`. `connection_id` keeps one connection's entries; `search` keeps
    /// the ones whose SQL contains it, ignoring case.
    pub fn list(
        &self,
        connection_id: Option<&str>,
        search: Option<&str>,
        limit: usize,
    ) -> Result<Vec<HistoryEntry>, HistoryError> {
        let _guard = self.lock();
        let needle = search
            .map(str::to_lowercase)
            .filter(|text| !text.is_empty());
        let entries = self
            .read_all()?
            .into_iter()
            .rev()
            .filter(|entry| connection_id.is_none_or(|id| entry.connection_id == id))
            .filter(|entry| {
                needle
                    .as_deref()
                    .is_none_or(|text| entry.sql.to_lowercase().contains(text))
            })
            .take(limit)
            .collect();
        Ok(entries)
    }

    /// Deletes the newest entry equal to `entry`; deleting one that is no longer there does nothing.
    pub fn remove(&self, entry: &HistoryEntry) -> Result<(), HistoryError> {
        let mut state = self.lock();
        let mut entries = self.read_all()?;
        let Some(at) = entries.iter().rposition(|kept| kept == entry) else {
            return Ok(());
        };
        entries.remove(at);
        self.rewrite(&entries)?;
        state.entries = Some(entries.len());
        Ok(())
    }

    /// Deletes every entry.
    pub fn clear(&self) -> Result<(), HistoryError> {
        let mut state = self.lock();
        match fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        state.entries = Some(0);
        Ok(())
    }

    /// The lock guards only the file, so a poisoned lock holds nothing inconsistent and is safe to take.
    fn lock(&self) -> MutexGuard<'_, FileState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every parsable entry, oldest first. A missing file is an empty history.
    fn read_all(&self) -> Result<Vec<HistoryEntry>, HistoryError> {
        let file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let mut entries = Vec::new();
        for line in BufReader::new(file).split(b'\n') {
            let bytes = line?;
            if let Ok(entry) = serde_json::from_slice::<HistoryEntry>(&bytes) {
                entries.push(entry);
            }
        }
        Ok(entries)
    }

    fn append_line(&self, entry: &HistoryEntry) -> Result<(), HistoryError> {
        self.create_dir()?;
        let mut line = serde_json::to_vec(entry).map_err(std::io::Error::other)?;
        line.push(b'\n');
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        file.write_all(&line)?;
        Ok(())
    }

    /// Replaces the file with `entries` through a temp file and a rename, so a crash never leaves half a file.
    fn rewrite(&self, entries: &[HistoryEntry]) -> Result<(), HistoryError> {
        let dir = self.create_dir()?;
        let mut temp = NamedTempFile::new_in(dir)?;
        for entry in entries {
            serde_json::to_writer(&mut temp, entry).map_err(std::io::Error::other)?;
            temp.write_all(b"\n")?;
        }
        temp.as_file().sync_all()?;
        temp.persist(&self.path).map_err(|error| error.error)?;
        Ok(())
    }

    fn create_dir(&self) -> Result<&Path, HistoryError> {
        let dir = match self.path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };
        fs::create_dir_all(dir)?;
        Ok(dir)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn entry(sql: &str, connection_id: &str) -> HistoryEntry {
        HistoryEntry {
            sql: sql.into(),
            connection_id: connection_id.into(),
            executed_at_ms: 1,
            duration_ms: 2,
            rows: Some(3),
            error: None,
        }
    }

    fn service_in(dir: &tempfile::TempDir, cap: usize) -> HistoryService {
        HistoryService::with_cap(dir.path().join("history.jsonl"), cap)
    }

    fn sqls(entries: &[HistoryEntry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.sql.as_str()).collect()
    }

    #[test]
    fn missing_file_is_an_empty_history() {
        let dir = tempfile::tempdir().unwrap();

        assert!(
            service_in(&dir, 10)
                .list(None, None, 10)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn appended_entries_come_back_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let history = service_in(&dir, 10);
        history.append(&entry("select 1", "a")).unwrap();
        history.append(&entry("select 2", "a")).unwrap();

        let listed = history.list(None, None, 10).unwrap();

        assert_eq!(sqls(&listed), ["select 2", "select 1"]);
        assert_eq!(listed[1], entry("select 1", "a"));
    }

    #[test]
    fn a_failed_entry_keeps_its_error() {
        let dir = tempfile::tempdir().unwrap();
        let history = service_in(&dir, 10);
        let failed = HistoryEntry {
            rows: None,
            error: Some("relation \"x\" does not exist".into()),
            ..entry("select * from x", "a")
        };
        history.append(&failed).unwrap();

        assert_eq!(history.list(None, None, 1).unwrap(), vec![failed]);
    }

    #[test]
    fn the_limit_keeps_the_newest() {
        let dir = tempfile::tempdir().unwrap();
        let history = service_in(&dir, 10);
        for n in 1..=4 {
            history.append(&entry(&format!("select {n}"), "a")).unwrap();
        }

        let listed = history.list(None, None, 2).unwrap();

        assert_eq!(sqls(&listed), ["select 4", "select 3"]);
    }

    #[test]
    fn appending_past_the_cap_drops_the_oldest() {
        let dir = tempfile::tempdir().unwrap();
        let history = service_in(&dir, 3);
        for n in 1..=5 {
            history.append(&entry(&format!("select {n}"), "a")).unwrap();
        }

        let listed = history.list(None, None, 10).unwrap();

        assert_eq!(sqls(&listed), ["select 5", "select 4", "select 3"]);
    }

    #[test]
    fn the_cap_holds_after_reopening_the_file() {
        let dir = tempfile::tempdir().unwrap();
        for n in 1..=3 {
            service_in(&dir, 3)
                .append(&entry(&format!("select {n}"), "a"))
                .unwrap();
        }
        let reopened = service_in(&dir, 3);
        reopened.append(&entry("select 4", "a")).unwrap();

        let listed = reopened.list(None, None, 10).unwrap();

        assert_eq!(sqls(&listed), ["select 4", "select 3", "select 2"]);
    }

    #[test]
    fn filters_by_connection() {
        let dir = tempfile::tempdir().unwrap();
        let history = service_in(&dir, 10);
        history.append(&entry("select 1", "a")).unwrap();
        history.append(&entry("select 2", "b")).unwrap();

        let listed = history.list(Some("b"), None, 10).unwrap();

        assert_eq!(sqls(&listed), ["select 2"]);
    }

    #[test]
    fn search_ignores_case() {
        let dir = tempfile::tempdir().unwrap();
        let history = service_in(&dir, 10);
        history.append(&entry("SELECT * FROM Orders", "a")).unwrap();
        history.append(&entry("select 1", "a")).unwrap();

        let listed = history.list(None, Some("orders"), 10).unwrap();

        assert_eq!(sqls(&listed), ["SELECT * FROM Orders"]);
    }

    #[test]
    fn an_empty_search_matches_everything() {
        let dir = tempfile::tempdir().unwrap();
        let history = service_in(&dir, 10);
        history.append(&entry("select 1", "a")).unwrap();

        assert_eq!(history.list(None, Some(""), 10).unwrap().len(), 1);
    }

    #[test]
    fn corrupt_lines_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let history = service_in(&dir, 10);
        history.append(&entry("select 1", "a")).unwrap();
        let path = dir.path().join("history.jsonl");
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"{not json\n\n\xff\xfe\n").unwrap();
        history.append(&entry("select 2", "a")).unwrap();

        let listed = history.list(None, None, 10).unwrap();

        assert_eq!(sqls(&listed), ["select 2", "select 1"]);
    }

    #[test]
    fn trimming_drops_corrupt_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.jsonl");
        fs::write(&path, b"garbage\n").unwrap();
        let history = HistoryService::with_cap(&path, 1);
        history.append(&entry("select 1", "a")).unwrap();
        history.append(&entry("select 2", "a")).unwrap();

        let text = fs::read_to_string(&path).unwrap();

        assert_eq!(text.lines().count(), 1);
        assert!(!text.contains("garbage"));
    }

    #[test]
    fn clear_removes_every_entry_and_allows_new_ones() {
        let dir = tempfile::tempdir().unwrap();
        let history = service_in(&dir, 10);
        history.append(&entry("select 1", "a")).unwrap();
        history.clear().unwrap();
        history.clear().unwrap();
        history.append(&entry("select 2", "a")).unwrap();

        assert_eq!(sqls(&history.list(None, None, 10).unwrap()), ["select 2"]);
    }

    #[test]
    fn remove_deletes_only_the_newest_equal_entry() {
        let dir = tempfile::tempdir().unwrap();
        let history = service_in(&dir, 10);
        history.append(&entry("select 1", "a")).unwrap();
        history.append(&entry("select 2", "a")).unwrap();
        history.append(&entry("select 1", "a")).unwrap();

        history.remove(&entry("select 1", "a")).unwrap();
        history.remove(&entry("select 9", "a")).unwrap();

        assert_eq!(
            sqls(&history.list(None, None, 10).unwrap()),
            ["select 2", "select 1"]
        );
    }

    #[test]
    fn concurrent_appends_lose_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let history = Arc::new(service_in(&dir, 1_000));
        let threads: Vec<_> = (0..8)
            .map(|thread| {
                let history = Arc::clone(&history);
                std::thread::spawn(move || {
                    for n in 0..25 {
                        history
                            .append(&entry(&format!("select {thread}-{n}"), "a"))
                            .unwrap();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }

        assert_eq!(history.list(None, None, 1_000).unwrap().len(), 200);
    }

    #[test]
    fn concurrent_appends_past_the_cap_keep_exactly_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        let history = Arc::new(service_in(&dir, 50));
        let threads: Vec<_> = (0..4)
            .map(|thread| {
                let history = Arc::clone(&history);
                std::thread::spawn(move || {
                    for n in 0..30 {
                        history
                            .append(&entry(&format!("select {thread}-{n}"), "a"))
                            .unwrap();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }

        assert_eq!(history.list(None, None, 1_000).unwrap().len(), 50);
    }
}
