use std::collections::BTreeMap;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::domain::DiagramLayout;
use crate::saved_queries::{OpenTab, OpenTabs, QueryFolder, SavedQuery};

mod folders;

/// Version written to new files; bump it and migrate on read when the format changes.
const FORMAT_VERSION: u32 = 1;

/// Why a saved query could not be read, written or changed. Messages carry no SQL.
#[derive(Debug, thiserror::Error, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SavedQueryError {
    /// The file exists but is not valid. It is left untouched so nothing is lost.
    #[error("the saved queries file is corrupt")]
    SavedQueriesCorrupt,
    /// The file was written by a newer version of Oxbow.
    #[error("the saved queries file has an unsupported version ({version})")]
    SavedQueriesUnsupportedVersion { version: u32 },
    /// The file system refused the read or write.
    #[error("could not access the saved queries file")]
    SavedQueriesIo {
        #[serde(skip)]
        #[source]
        source: std::io::Error,
    },
    /// No query with this id is saved for the connection (it was deleted meanwhile).
    #[error("saved query {id} does not exist")]
    SavedQueryNotFound { id: String },
    /// The name is empty or only whitespace.
    #[error("a saved query needs a name")]
    EmptyQueryName,
    /// No folder with this id exists for the connection (it was deleted meanwhile).
    #[error("query folder {id} does not exist")]
    QueryFolderNotFound { id: String },
    /// A folder name is empty or only whitespace.
    #[error("a query folder needs a name")]
    EmptyFolderName,
}

impl From<std::io::Error> for SavedQueryError {
    fn from(source: std::io::Error) -> Self {
        Self::SavedQueriesIo { source }
    }
}

#[derive(Serialize, Deserialize)]
struct FileContents {
    version: u32,
    queries: Vec<SavedQuery>,
    /// The tabs to reopen, by connection id. Absent in files written before tabs were remembered.
    #[serde(default)]
    open_tabs: BTreeMap<String, OpenTabs>,
    /// Where the tables of each diagram were left, by connection id, then schema. Absent in files written
    /// before diagrams.
    #[serde(default)]
    diagram_layouts: BTreeMap<String, BTreeMap<String, DiagramLayout>>,
    /// The folders of each connection's queries, by connection id, in the order they were created. Absent in
    /// files written before folders.
    #[serde(default)]
    query_folders: BTreeMap<String, Vec<QueryFolder>>,
    /// The user's own order of each connection's folders and queries, by connection id: every id in the order the
    /// sidebar shows them, a folder followed by its queries. Absent until something is moved by hand; it can miss
    /// ids or name deleted ones.
    #[serde(default)]
    query_order: BTreeMap<String, Vec<String>>,
}

/// What `save` writes: a new query when `id` is `None`, otherwise the replacement of that query.
#[derive(Debug, Clone, Copy)]
pub struct QueryDraft<'a> {
    pub connection_id: &'a str,
    pub id: Option<&'a str>,
    pub name: &'a str,
    pub sql: &'a str,
    /// The folder a new query goes in (`None`: loose). A replaced query stays where it is.
    pub folder_id: Option<&'a str>,
}

/// Every connection's saved queries, and the tabs each connection had open, in one JSON file at an injected path.
///
/// Writes hold a lock across their read-modify-write, so concurrent calls on one store never lose each
/// other's changes; each write replaces the file atomically (temp file + rename). Use one store per file.
#[derive(Debug)]
pub struct SavedQueryStore {
    path: PathBuf,
    write_lock: Mutex<()>,
}

impl SavedQueryStore {
    /// Creates a store over `path`. The file and its directory are created on the first save.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            write_lock: Mutex::new(()),
        }
    }

    /// The queries of `connection_id`, in the order they were first saved. A missing file is empty.
    pub fn list(&self, connection_id: &str) -> Result<Vec<SavedQuery>, SavedQueryError> {
        Ok(self
            .read_all()?
            .queries
            .into_iter()
            .filter(|query| query.connection_id == connection_id)
            .collect())
    }

    /// Saves `draft` at `now_ms` and returns what was stored. A new query gets a fresh id and goes in the
    /// draft's folder, which must exist; an existing one keeps its id, position and folder. The name is trimmed
    /// and must not be empty.
    pub fn save(&self, draft: QueryDraft<'_>, now_ms: u64) -> Result<SavedQuery, SavedQueryError> {
        let name = valid_name(draft.name)?;
        let _guard = self.lock_writes();
        let mut contents = self.read_all()?;
        let Some(id) = draft.id else {
            if let Some(folder_id) = draft.folder_id {
                folders::ensure_folder(&contents.query_folders, draft.connection_id, folder_id)?;
            }
            let queries = &mut contents.queries;
            let query = SavedQuery {
                id: fresh_id(queries, now_ms),
                connection_id: draft.connection_id.to_owned(),
                name,
                sql: draft.sql.to_owned(),
                updated_at_ms: now_ms,
                folder_id: draft.folder_id.map(str::to_owned),
            };
            queries.push(query.clone());
            self.write(contents)?;
            return Ok(query);
        };
        let saved = find_mut(&mut contents.queries, draft.connection_id, id)?;
        saved.name = name;
        saved.sql = draft.sql.to_owned();
        saved.updated_at_ms = now_ms;
        let query = saved.clone();
        self.write(contents)?;
        Ok(query)
    }

    /// Gives the query `id` of `connection_id` a new (trimmed, non-empty) name; its SQL is kept.
    pub fn rename(
        &self,
        connection_id: &str,
        id: &str,
        name: &str,
        now_ms: u64,
    ) -> Result<SavedQuery, SavedQueryError> {
        let name = valid_name(name)?;
        let _guard = self.lock_writes();
        let mut contents = self.read_all()?;
        let saved = find_mut(&mut contents.queries, connection_id, id)?;
        saved.name = name;
        saved.updated_at_ms = now_ms;
        let query = saved.clone();
        self.write(contents)?;
        Ok(query)
    }

    /// Removes the query `id` of `connection_id`, and its tab from the tabs to reopen. Deleting a missing
    /// query succeeds.
    pub fn delete(&self, connection_id: &str, id: &str) -> Result<(), SavedQueryError> {
        let _guard = self.lock_writes();
        let mut contents = self.read_all()?;
        let before = contents.queries.len();
        contents
            .queries
            .retain(|query| !(query.connection_id == connection_id && query.id == id));
        if contents.queries.len() == before {
            return Ok(());
        }
        if let Some(open) = contents.open_tabs.get_mut(connection_id) {
            *open = without_query(open, id);
        }
        self.write(contents)
    }

    /// The tabs `connection_id` had open when they were last saved; none when nothing was saved.
    pub fn open_tabs(&self, connection_id: &str) -> Result<OpenTabs, SavedQueryError> {
        Ok(self
            .read_all()?
            .open_tabs
            .remove(connection_id)
            .unwrap_or_default())
    }

    /// Remembers the tabs of `connection_id`, replacing the previous layout. Tabs of queries that no longer
    /// exist are dropped, and `active` follows its tab. An empty layout removes the entry.
    pub fn save_open_tabs(
        &self,
        connection_id: &str,
        tabs: OpenTabs,
    ) -> Result<(), SavedQueryError> {
        let _guard = self.lock_writes();
        let mut contents = self.read_all()?;
        let known = |id: &str| {
            contents
                .queries
                .iter()
                .any(|query| query.connection_id == connection_id && query.id == id)
        };
        let tabs = keep_matching(&tabs, |tab| match tab {
            OpenTab::Query { query_id } => known(query_id),
            OpenTab::Table { .. } | OpenTab::Diagram { .. } | OpenTab::File { .. } => true,
        });
        if tabs.tabs.is_empty() {
            if contents.open_tabs.remove(connection_id).is_none() {
                return Ok(());
            }
        } else if contents.open_tabs.get(connection_id) == Some(&tabs) {
            return Ok(());
        } else {
            contents.open_tabs.insert(connection_id.to_owned(), tabs);
        }
        self.write(contents)
    }

    /// Where the tables of `schema`'s diagram were left on `connection_id`; empty when nothing was saved.
    pub fn diagram_layout(
        &self,
        connection_id: &str,
        schema: &str,
    ) -> Result<DiagramLayout, SavedQueryError> {
        Ok(self
            .read_all()?
            .diagram_layouts
            .remove(connection_id)
            .and_then(|mut schemas| schemas.remove(schema))
            .unwrap_or_default())
    }

    /// Remembers where the tables of `schema`'s diagram are, replacing what was saved. An empty layout
    /// removes the entry.
    pub fn save_diagram_layout(
        &self,
        connection_id: &str,
        schema: &str,
        layout: DiagramLayout,
    ) -> Result<(), SavedQueryError> {
        let _guard = self.lock_writes();
        let mut contents = self.read_all()?;
        let schemas = contents
            .diagram_layouts
            .entry(connection_id.to_owned())
            .or_default();
        if schemas.get(schema) == Some(&layout) {
            return Ok(());
        }
        if layout.positions.is_empty() {
            if schemas.remove(schema).is_none() {
                return Ok(());
            }
            if schemas.is_empty() {
                contents.diagram_layouts.remove(connection_id);
            }
        } else {
            schemas.insert(schema.to_owned(), layout);
        }
        self.write(contents)
    }

    fn read_all(&self) -> Result<FileContents, SavedQueryError> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(FileContents {
                    version: FORMAT_VERSION,
                    queries: Vec::new(),
                    open_tabs: BTreeMap::new(),
                    diagram_layouts: BTreeMap::new(),
                    query_folders: BTreeMap::new(),
                    query_order: BTreeMap::new(),
                });
            }
            Err(error) => return Err(error.into()),
        };
        let contents: FileContents =
            serde_json::from_slice(&bytes).map_err(|_| SavedQueryError::SavedQueriesCorrupt)?;
        if contents.version > FORMAT_VERSION {
            return Err(SavedQueryError::SavedQueriesUnsupportedVersion {
                version: contents.version,
            });
        }
        Ok(contents)
    }

    /// The lock guards no data, only the file, so a poisoned lock is safe to take.
    fn lock_writes(&self) -> MutexGuard<'_, ()> {
        self.write_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes a uniquely named temp file next to the target, then renames it over, so a crash never
    /// leaves half a file.
    fn write(&self, contents: FileContents) -> Result<(), SavedQueryError> {
        let dir = match self.path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };
        std::fs::create_dir_all(dir)?;

        let contents = FileContents {
            version: FORMAT_VERSION,
            ..contents
        };
        let json = serde_json::to_vec_pretty(&contents)
            .map_err(|_| SavedQueryError::SavedQueriesCorrupt)?;

        // Dropping a `NamedTempFile` (also the one inside a failed `persist`) deletes it.
        let mut temp = NamedTempFile::new_in(dir)?;
        temp.write_all(&json)?;
        temp.as_file().sync_all()?;
        temp.persist(&self.path).map_err(|error| error.error)?;
        Ok(())
    }
}

/// `tabs` without the tabs `keep` rejects; `active` keeps pointing at the same tab, or at none when that
/// tab was dropped.
fn keep_matching(tabs: &OpenTabs, keep: impl Fn(&OpenTab) -> bool) -> OpenTabs {
    let mut kept = Vec::new();
    let mut active = None;
    for (index, tab) in tabs.tabs.iter().enumerate() {
        if !keep(tab) {
            continue;
        }
        if tabs.active == Some(index) {
            active = Some(kept.len());
        }
        kept.push(tab.clone());
    }
    OpenTabs { tabs: kept, active }
}

fn without_query(tabs: &OpenTabs, id: &str) -> OpenTabs {
    keep_matching(
        tabs,
        |tab| !matches!(tab, OpenTab::Query { query_id } if query_id == id),
    )
}

fn valid_name(name: &str) -> Result<String, SavedQueryError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(SavedQueryError::EmptyQueryName);
    }
    Ok(trimmed.to_owned())
}

fn find_mut<'a>(
    queries: &'a mut [SavedQuery],
    connection_id: &str,
    id: &str,
) -> Result<&'a mut SavedQuery, SavedQueryError> {
    queries
        .iter_mut()
        .find(|query| query.connection_id == connection_id && query.id == id)
        .ok_or_else(|| SavedQueryError::SavedQueryNotFound { id: id.to_owned() })
}

/// `q<millis in hex>`, with a `-<n>` suffix when several queries are saved in the same millisecond.
fn fresh_id(queries: &[SavedQuery], now_ms: u64) -> String {
    let base = format!("q{now_ms:x}");
    let taken = |candidate: &str| queries.iter().any(|query| query.id == candidate);
    if !taken(&base) {
        return base;
    }
    (2_u32..)
        .map(|n| format!("{base}-{n}"))
        .find(|candidate| !taken(candidate))
        .unwrap_or(base)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{TableKind, TablePosition};

    fn store_in(dir: &tempfile::TempDir) -> SavedQueryStore {
        SavedQueryStore::new(dir.path().join("saved-queries.json"))
    }

    fn draft<'a>(connection_id: &'a str, name: &'a str, sql: &'a str) -> QueryDraft<'a> {
        QueryDraft {
            connection_id,
            id: None,
            name,
            sql,
            folder_id: None,
        }
    }

    #[test]
    fn missing_file_is_an_empty_list() {
        let dir = tempfile::tempdir().unwrap();

        assert!(store_in(&dir).list("c1").unwrap().is_empty());
    }

    #[test]
    fn saved_query_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);

        let saved = store
            .save(draft("c1", "Late shipments", "select 1"), 1_000)
            .unwrap();

        assert_eq!(
            saved,
            SavedQuery {
                id: "q3e8".into(),
                connection_id: "c1".into(),
                name: "Late shipments".into(),
                sql: "select 1".into(),
                updated_at_ms: 1_000,
                folder_id: None,
            }
        );
        assert_eq!(store.list("c1").unwrap(), vec![saved]);
    }

    #[test]
    fn a_reopened_store_reads_what_was_saved() {
        let dir = tempfile::tempdir().unwrap();
        let saved = store_in(&dir)
            .save(draft("c1", "A", "select 1"), 5)
            .unwrap();

        assert_eq!(store_in(&dir).list("c1").unwrap(), vec![saved]);
    }

    #[test]
    fn list_keeps_only_the_connections_queries_in_save_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        store.save(draft("c1", "First", ""), 1).unwrap();
        store.save(draft("c2", "Other", ""), 2).unwrap();
        store.save(draft("c1", "Second", ""), 3).unwrap();

        let names: Vec<String> = store
            .list("c1")
            .unwrap()
            .into_iter()
            .map(|query| query.name)
            .collect();

        assert_eq!(names, vec!["First", "Second"]);
    }

    #[test]
    fn saving_with_an_id_replaces_the_query_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let first = store.save(draft("c1", "First", "select 1"), 1).unwrap();
        store.save(draft("c1", "Second", "select 2"), 2).unwrap();

        let updated = store
            .save(
                QueryDraft {
                    id: Some(&first.id),
                    ..draft("c1", "First", "select 42")
                },
                9,
            )
            .unwrap();

        let list = store.list("c1").unwrap();
        assert_eq!(list[0], updated);
        assert_eq!(updated.sql, "select 42");
        assert_eq!(updated.updated_at_ms, 9);
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn saving_an_unknown_id_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let result = store_in(&dir).save(
            QueryDraft {
                id: Some("nope"),
                ..draft("c1", "A", "")
            },
            1,
        );

        assert!(matches!(
            result,
            Err(SavedQueryError::SavedQueryNotFound { id }) if id == "nope"
        ));
    }

    #[test]
    fn an_id_of_another_connection_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let other = store.save(draft("c2", "Theirs", ""), 1).unwrap();

        let result = store.rename("c1", &other.id, "Mine", 2);

        assert!(matches!(
            result,
            Err(SavedQueryError::SavedQueryNotFound { .. })
        ));
    }

    #[test]
    fn rename_changes_only_the_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let saved = store.save(draft("c1", "Old", "select 1"), 1).unwrap();

        let renamed = store.rename("c1", &saved.id, "  New name ", 2).unwrap();

        assert_eq!(renamed.name, "New name");
        assert_eq!(renamed.sql, "select 1");
        assert_eq!(store.list("c1").unwrap(), vec![renamed]);
    }

    #[test]
    fn a_blank_name_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);

        assert!(matches!(
            store.save(draft("c1", "   ", ""), 1),
            Err(SavedQueryError::EmptyQueryName)
        ));
        assert!(store.list("c1").unwrap().is_empty());
    }

    #[test]
    fn delete_removes_only_that_query() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let first = store.save(draft("c1", "First", ""), 1).unwrap();
        let second = store.save(draft("c1", "Second", ""), 2).unwrap();

        store.delete("c1", &first.id).unwrap();

        assert_eq!(store.list("c1").unwrap(), vec![second]);
    }

    #[test]
    fn delete_of_an_unknown_id_is_ok() {
        let dir = tempfile::tempdir().unwrap();

        assert!(store_in(&dir).delete("c1", "zzz").is_ok());
    }

    #[test]
    fn queries_saved_in_the_same_millisecond_get_distinct_ids() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);

        let a = store.save(draft("c1", "A", ""), 7).unwrap();
        let b = store.save(draft("c1", "B", ""), 7).unwrap();
        let c = store.save(draft("c1", "C", ""), 7).unwrap();

        assert_eq!([a.id, b.id, c.id], ["q7", "q7-2", "q7-3"]);
    }

    #[test]
    fn corrupt_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("saved-queries.json"), "{ not json").unwrap();

        let result = store_in(&dir).list("c1");

        assert!(matches!(result, Err(SavedQueryError::SavedQueriesCorrupt)));
    }

    #[test]
    fn saving_over_a_corrupt_file_fails_and_leaves_it_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("saved-queries.json");
        std::fs::write(&path, "{ not json").unwrap();

        let result = store_in(&dir).save(draft("c1", "A", ""), 1);

        assert!(matches!(result, Err(SavedQueryError::SavedQueriesCorrupt)));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
    }

    #[test]
    fn file_from_a_newer_version_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("saved-queries.json"),
            r#"{"version":99,"queries":[]}"#,
        )
        .unwrap();

        let result = store_in(&dir).list("c1");

        assert!(matches!(
            result,
            Err(SavedQueryError::SavedQueriesUnsupportedVersion { version: 99 })
        ));
    }

    #[test]
    fn saving_leaves_no_temp_files_behind() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let saved = store.save(draft("c1", "A", ""), 1).unwrap();
        store.rename("c1", &saved.id, "B", 2).unwrap();

        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();

        assert_eq!(names, vec![std::ffi::OsString::from("saved-queries.json")]);
    }

    #[test]
    fn concurrent_saves_from_several_threads_keep_every_query() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let names: Vec<String> = (0..16).map(|index| format!("Query {index}")).collect();

        std::thread::scope(|scope| {
            for name in &names {
                let store = &store;
                scope.spawn(move || store.save(draft("c1", name, "select 1"), 42).unwrap());
            }
        });

        let saved = store.list("c1").unwrap();
        let mut saved_names: Vec<String> = saved.iter().map(|query| query.name.clone()).collect();
        saved_names.sort();
        let mut expected = names.clone();
        expected.sort();
        assert_eq!(saved_names, expected);
        let mut ids: Vec<&str> = saved.iter().map(|query| query.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), names.len());
    }

    #[test]
    fn save_creates_missing_parent_directories() {
        let dir = tempfile::tempdir().unwrap();
        let store = SavedQueryStore::new(dir.path().join("nested/deeper/saved-queries.json"));

        store.save(draft("c1", "A", ""), 1).unwrap();

        assert_eq!(store.list("c1").unwrap().len(), 1);
    }

    fn tabs(ids: &[&str], active: Option<usize>) -> OpenTabs {
        OpenTabs {
            tabs: ids
                .iter()
                .map(|id| OpenTab::Query {
                    query_id: (*id).to_owned(),
                })
                .collect(),
            active,
        }
    }

    #[test]
    fn no_saved_layout_is_no_tabs() {
        let dir = tempfile::tempdir().unwrap();

        assert_eq!(store_in(&dir).open_tabs("c1").unwrap(), OpenTabs::default());
    }

    #[test]
    fn open_tabs_round_trip_in_order_with_the_active_one() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let a = store.save(draft("c1", "A", ""), 1).unwrap();
        let b = store.save(draft("c1", "B", ""), 2).unwrap();
        let layout = OpenTabs {
            tabs: vec![
                OpenTab::Table {
                    schema: Some("public".into()),
                    table: "orders".into(),
                    table_kind: TableKind::View,
                },
                OpenTab::Query { query_id: b.id },
                OpenTab::Query { query_id: a.id },
            ],
            active: Some(1),
        };

        store.save_open_tabs("c1", layout.clone()).unwrap();

        assert_eq!(store_in(&dir).open_tabs("c1").unwrap(), layout);
    }

    fn layout(positions: &[(&str, f64, f64)]) -> DiagramLayout {
        DiagramLayout {
            positions: positions
                .iter()
                .map(|&(table, x, y)| (table.to_owned(), TablePosition { x, y }))
                .collect(),
        }
    }

    #[test]
    fn diagram_layouts_round_trip_per_connection_and_schema() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let public = layout(&[("orders", 10.0, 20.5), ("users", -40.0, 0.0)]);
        let audit = layout(&[("log", 0.0, 0.0)]);
        store
            .save_diagram_layout("c1", "public", public.clone())
            .unwrap();
        store
            .save_diagram_layout("c1", "audit", audit.clone())
            .unwrap();

        let reread = store_in(&dir);
        assert_eq!(reread.diagram_layout("c1", "public").unwrap(), public);
        assert_eq!(reread.diagram_layout("c1", "audit").unwrap(), audit);
        assert_eq!(
            reread.diagram_layout("c2", "public").unwrap(),
            DiagramLayout::default()
        );
    }

    #[test]
    fn an_empty_diagram_layout_removes_the_entry_and_keeps_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let a = store.save(draft("c1", "A", "select 1"), 1).unwrap();
        store
            .save_diagram_layout("c1", "public", layout(&[("t", 1.0, 2.0)]))
            .unwrap();

        store
            .save_diagram_layout("c1", "public", DiagramLayout::default())
            .unwrap();

        assert_eq!(
            store.diagram_layout("c1", "public").unwrap(),
            DiagramLayout::default()
        );
        assert_eq!(store.list("c1").unwrap(), vec![a]);
        let file = std::fs::read_to_string(dir.path().join("saved-queries.json")).unwrap();
        assert!(!file.contains("\"public\""), "{file}");
    }

    #[test]
    fn open_tabs_are_kept_per_connection() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let layout = OpenTabs {
            tabs: vec![OpenTab::Table {
                schema: None,
                table: "t".into(),
                table_kind: TableKind::Table,
            }],
            active: Some(0),
        };
        store.save_open_tabs("c1", layout.clone()).unwrap();

        assert_eq!(store.open_tabs("c2").unwrap(), OpenTabs::default());
        assert_eq!(store.open_tabs("c1").unwrap(), layout);
    }

    #[test]
    fn saving_open_tabs_does_not_touch_the_queries() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let saved = store.save(draft("c1", "A", "select 1"), 1).unwrap();

        store
            .save_open_tabs("c1", tabs(&[&saved.id], Some(0)))
            .unwrap();

        assert_eq!(store.list("c1").unwrap(), vec![saved]);
    }

    #[test]
    fn open_tabs_of_unknown_queries_are_dropped_and_active_follows() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let real = store.save(draft("c1", "A", ""), 1).unwrap();

        store
            .save_open_tabs("c1", tabs(&["gone", &real.id], Some(1)))
            .unwrap();

        assert_eq!(store.open_tabs("c1").unwrap(), tabs(&[&real.id], Some(0)));
    }

    #[test]
    fn deleting_a_query_removes_its_tab() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let a = store.save(draft("c1", "A", ""), 1).unwrap();
        let b = store.save(draft("c1", "B", ""), 2).unwrap();
        store
            .save_open_tabs("c1", tabs(&[&a.id, &b.id], Some(1)))
            .unwrap();

        store.delete("c1", &a.id).unwrap();

        assert_eq!(store.open_tabs("c1").unwrap(), tabs(&[&b.id], Some(0)));
    }

    #[test]
    fn an_empty_layout_forgets_the_connection() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let a = store.save(draft("c1", "A", ""), 1).unwrap();
        store.save_open_tabs("c1", tabs(&[&a.id], None)).unwrap();

        store.save_open_tabs("c1", OpenTabs::default()).unwrap();

        assert_eq!(store.open_tabs("c1").unwrap(), OpenTabs::default());
    }

    #[test]
    fn a_file_without_open_tabs_still_reads() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("saved-queries.json"),
            r#"{ "version": 1, "queries": [] }"#,
        )
        .unwrap();

        assert_eq!(store_in(&dir).open_tabs("c1").unwrap(), OpenTabs::default());
    }

    #[test]
    fn errors_serialize_with_unique_kinds() {
        let json =
            serde_json::to_value(SavedQueryError::SavedQueryNotFound { id: "q1".into() }).unwrap();

        assert_eq!(
            json,
            serde_json::json!({ "kind": "savedQueryNotFound", "id": "q1" })
        );
    }
}
