//! The log of what agents asked for: one JSON object per line in `mcp-activity.jsonl`, in the app data dir.
//! It never holds row data or secrets: the SQL, the outcome and counts only.

use std::fs::OpenOptions;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Past this size the log moves to `<name>.1` (replacing the previous one) and a new file starts.
const ROTATE_AT_BYTES: u64 = 5 * 1024 * 1024;

/// Entries older than this are dropped from the log.
const RETENTION_DAYS: i64 = 30;

/// How often an app that stays open prunes the log (it also prunes on the first write after starting).
const PRUNE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActivityResult {
    Done,
    /// Refused by Oxbow before reaching the database: sharing off, or not a read.
    Blocked,
    /// The database or the connection failed.
    Error,
    /// Proposed changes sent to Oxbow for the user to review; nothing ran.
    Review,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntry {
    /// RFC 3339, UTC.
    pub at: String,
    /// The client's name from its `clientInfo` (`claude-code`), when it sent one.
    pub client: Option<String>,
    pub tool: String,
    pub connection_id: Option<String>,
    pub connection_name: Option<String>,
    pub sql: Option<String>,
    pub result: ActivityResult,
    pub rows: Option<u64>,
    pub millis: u64,
    pub message: Option<String>,
}

/// Hears every new entry, for the live list in Settings.
pub type ActivityListener = Arc<dyn Fn(&ActivityEntry) + Send + Sync>;

pub struct ActivityLog {
    path: PathBuf,
    /// Held while writing; holds when the log was last pruned (`None` until the first write).
    write_lock: Mutex<Option<Instant>>,
    listener: Option<ActivityListener>,
}

impl ActivityLog {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            write_lock: Mutex::new(None),
            listener: None,
        }
    }

    pub fn with_listener(mut self, listener: ActivityListener) -> Self {
        self.listener = Some(listener);
        self
    }

    /// Appends `entry`. A log that cannot be written must not fail the tool call, so errors are only logged.
    pub fn record(&self, entry: &ActivityEntry) {
        if let Err(error) = self.append(entry) {
            log::error!("could not write the MCP activity log: {error}");
        }
        if let Some(listener) = &self.listener {
            listener(entry);
        }
    }

    /// The last `limit` entries, newest first, only those of `connection_id` when given. Lines that do not parse
    /// are skipped.
    pub fn recent(
        &self,
        limit: usize,
        connection_id: Option<&str>,
    ) -> std::io::Result<Vec<ActivityEntry>> {
        let file = match std::fs::File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut entries: Vec<ActivityEntry> = BufReader::new(file)
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| serde_json::from_str::<ActivityEntry>(&line).ok())
            .filter(|entry| {
                connection_id.is_none_or(|id| entry.connection_id.as_deref() == Some(id))
            })
            .collect();
        entries.reverse();
        entries.truncate(limit);
        Ok(entries)
    }

    /// The file the log is written to, for showing it in the file manager.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Deletes the entries of `connection_id`, or the whole log and its rotated copy when `None`.
    pub fn clear(&self, connection_id: Option<&str>) -> std::io::Result<()> {
        let _guard = self.lock();
        if let Some(id) = connection_id {
            let other_connection = |line: &str| {
                serde_json::from_str::<ActivityEntry>(line)
                    .is_ok_and(|entry| entry.connection_id.as_deref() != Some(id))
            };
            retain_lines(&self.path, other_connection)?;
            return retain_lines(&rotated(&self.path), other_connection);
        }
        for path in [self.path.clone(), rotated(&self.path)] {
            match std::fs::remove_file(path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }

    fn append(&self, entry: &ActivityEntry) -> std::io::Result<()> {
        let mut guard = self.lock();
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        if guard.is_none_or(|last| last.elapsed() >= PRUNE_EVERY) {
            *guard = Some(Instant::now());
            if let Err(error) = self.prune(retention_cutoff()) {
                log::error!("could not prune the MCP activity log: {error}");
            }
        }
        if std::fs::metadata(&self.path).is_ok_and(|meta| meta.len() >= ROTATE_AT_BYTES) {
            std::fs::rename(&self.path, rotated(&self.path))?;
        }
        let mut line = serde_json::to_string(entry).map_err(std::io::Error::other)?;
        line.push('\n');
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?
            .write_all(line.as_bytes())
    }

    /// Rewrites the log and its rotated copy without the entries older than `cutoff`.
    fn prune(&self, cutoff: jiff::Timestamp) -> std::io::Result<()> {
        let recent = |line: &str| is_recent(line, cutoff);
        retain_lines(&self.path, recent)?;
        retain_lines(&rotated(&self.path), recent)
    }

    fn lock(&self) -> MutexGuard<'_, Option<Instant>> {
        self.write_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Rewrites `path` with only the lines `keep` accepts. The file is only rewritten when something goes, so the
/// usual run costs one read.
fn retain_lines(path: &Path, keep: impl Fn(&str) -> bool) -> std::io::Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let mut kept = String::new();
    let mut dropped = false;
    for line in text.lines() {
        if keep(line) {
            kept.push_str(line);
            kept.push('\n');
        } else {
            dropped = true;
        }
    }
    if !dropped {
        return Ok(());
    }
    let temp = rotated_with(path, ".tmp");
    std::fs::write(&temp, kept)?;
    std::fs::rename(temp, path)
}

fn rotated(path: &Path) -> PathBuf {
    rotated_with(path, ".1")
}

fn rotated_with(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

fn retention_cutoff() -> jiff::Timestamp {
    jiff::Timestamp::now() - jiff::SignedDuration::from_hours(RETENTION_DAYS * 24)
}

/// Whether a log line is an entry at or after `cutoff`.
fn is_recent(line: &str, cutoff: jiff::Timestamp) -> bool {
    serde_json::from_str::<ActivityEntry>(line)
        .ok()
        .and_then(|entry| entry.at.parse::<jiff::Timestamp>().ok())
        .is_some_and(|at| at >= cutoff)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(tool: &str) -> ActivityEntry {
        ActivityEntry {
            at: jiff::Timestamp::now().to_string(),
            client: Some("claude-code".into()),
            tool: tool.into(),
            connection_id: None,
            connection_name: None,
            sql: None,
            result: ActivityResult::Done,
            rows: None,
            millis: 3,
            message: None,
        }
    }

    #[test]
    fn recent_entries_come_newest_first_and_capped() {
        let dir = tempfile::tempdir().unwrap();
        let log = ActivityLog::new(dir.path().join("mcp-activity.jsonl"));
        for tool in ["a", "b", "c"] {
            log.record(&entry(tool));
        }
        let tools: Vec<_> = log
            .recent(2, None)
            .unwrap()
            .into_iter()
            .map(|entry| entry.tool)
            .collect();
        assert_eq!(tools, ["c", "b"]);
    }

    #[test]
    fn clearing_empties_the_log() {
        let dir = tempfile::tempdir().unwrap();
        let log = ActivityLog::new(dir.path().join("mcp-activity.jsonl"));
        log.record(&entry("a"));
        log.clear(None).unwrap();
        assert!(log.recent(10, None).unwrap().is_empty());
    }

    #[test]
    fn clearing_one_connection_keeps_the_others_entries() {
        let dir = tempfile::tempdir().unwrap();
        let log = ActivityLog::new(dir.path().join("mcp-activity.jsonl"));
        for (tool, connection) in [("a", "c1"), ("b", "c2"), ("c", "c1")] {
            log.record(&ActivityEntry {
                connection_id: Some(connection.into()),
                ..entry(tool)
            });
        }
        log.clear(Some("c1")).unwrap();
        let tools: Vec<_> = log
            .recent(10, None)
            .unwrap()
            .into_iter()
            .map(|entry| entry.tool)
            .collect();
        assert_eq!(tools, ["b"]);
    }

    fn aged(tool: &str, days: i64) -> ActivityEntry {
        let at = jiff::Timestamp::now() - jiff::SignedDuration::from_hours(days * 24);
        ActivityEntry {
            at: at.to_string(),
            ..entry(tool)
        }
    }

    fn write_lines(path: &Path, entries: &[ActivityEntry]) {
        let text: String = entries
            .iter()
            .map(|entry| format!("{}\n", serde_json::to_string(entry).unwrap()))
            .collect();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn entries_older_than_thirty_days_are_dropped_on_the_first_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mcp-activity.jsonl");
        write_lines(&path, &[aged("old", 31), aged("edge", 29), aged("new", 1)]);
        let log = ActivityLog::new(&path);
        log.record(&entry("now"));
        let tools: Vec<_> = log
            .recent(10, None)
            .unwrap()
            .into_iter()
            .map(|entry| entry.tool)
            .collect();
        assert_eq!(tools, ["now", "new", "edge"]);
    }

    #[test]
    fn pruning_also_drops_old_entries_from_the_rotated_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mcp-activity.jsonl");
        write_lines(&rotated(&path), &[aged("old", 31), aged("kept", 2)]);
        ActivityLog::new(&path).prune(retention_cutoff()).unwrap();
        let rotated_text = std::fs::read_to_string(rotated(&path)).unwrap();
        assert!(!rotated_text.contains("\"old\""));
        assert!(rotated_text.contains("\"kept\""));
    }

    #[test]
    fn pruning_leaves_a_log_without_old_entries_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mcp-activity.jsonl");
        write_lines(&path, &[aged("new", 1)]);
        let before = std::fs::read_to_string(&path).unwrap();
        ActivityLog::new(&path).prune(retention_cutoff()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    }

    #[test]
    fn the_log_is_pruned_once_not_on_every_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mcp-activity.jsonl");
        let log = ActivityLog::new(&path);
        log.record(&entry("first"));
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str(&format!(
            "{}\n",
            serde_json::to_string(&aged("old", 40)).unwrap()
        ));
        std::fs::write(&path, text).unwrap();
        log.record(&entry("second"));
        assert_eq!(log.recent(10, None).unwrap().len(), 3);
    }

    #[test]
    fn recent_can_be_limited_to_one_connection() {
        let dir = tempfile::tempdir().unwrap();
        let log = ActivityLog::new(dir.path().join("mcp-activity.jsonl"));
        for (tool, connection) in [
            ("a", Some("one")),
            ("b", Some("two")),
            ("c", None),
            ("d", Some("one")),
        ] {
            log.record(&ActivityEntry {
                connection_id: connection.map(Into::into),
                ..entry(tool)
            });
        }
        let tools = |id| -> Vec<String> {
            log.recent(10, id)
                .unwrap()
                .into_iter()
                .map(|entry| entry.tool)
                .collect()
        };
        assert_eq!(tools(Some("one")), ["d", "a"]);
        assert_eq!(tools(Some("none")), Vec::<String>::new());
        assert_eq!(tools(None), ["d", "c", "b", "a"]);
    }
}
