use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::connections::{ConnectionGroup, ConnectionLayout, LayoutEntry};
use crate::domain::ConnectionConfig;

/// Version written to new files; bump it and migrate on read when the format changes.
const FORMAT_VERSION: u32 = 1;

/// Why the connections file could not be read or written.
///
/// Messages carry no connection data.
#[derive(Debug, thiserror::Error, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ConnectionStoreError {
    /// The file exists but is not valid. It is left untouched so nothing is lost.
    #[error("the saved connections file is corrupt")]
    Corrupt,
    /// The file was written by a newer version of Oxbow.
    #[error("the saved connections file has an unsupported version ({version})")]
    UnsupportedVersion { version: u32 },
    /// The file system refused the read or write.
    #[error("could not access the saved connections file")]
    Io {
        #[serde(skip)]
        #[source]
        source: std::io::Error,
    },
}

impl From<std::io::Error> for ConnectionStoreError {
    fn from(source: std::io::Error) -> Self {
        Self::Io { source }
    }
}

/// The file's shape. Fields added after version 1 are optional (`serde(default)`), so an older file still
/// loads, and an older Oxbow ignores them when it reads a newer file.
#[derive(Default, Serialize, Deserialize)]
struct FileContents {
    version: u32,
    connections: Vec<ConnectionConfig>,
    /// Missing in files saved before groups existed.
    #[serde(default)]
    groups: Vec<ConnectionGroup>,
    /// The top-level order of the connection list. Missing in files saved before it had a free order; see
    /// [`ConnectionLayout`].
    #[serde(default)]
    order: Vec<LayoutEntry>,
}

impl FileContents {
    fn layout(&self) -> ConnectionLayout {
        ConnectionLayout {
            order: self.order.clone(),
            groups: self.groups.clone(),
        }
    }
}

/// Saved [`ConnectionConfig`]s and their [`ConnectionLayout`] in a single JSON file at an injected path.
///
/// Writes are serialized: every change holds a lock across its read-modify-write, so concurrent calls on one
/// store never lose each other's changes. Use one store per file.
#[derive(Debug)]
pub struct ConnectionStore {
    path: PathBuf,
    write_lock: Mutex<()>,
}

impl ConnectionStore {
    /// Creates a store over `path`. The file and its directory are created on the first save.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            write_lock: Mutex::new(()),
        }
    }

    /// All saved connections, in insertion order. A missing file is an empty list.
    pub fn list(&self) -> Result<Vec<ConnectionConfig>, ConnectionStoreError> {
        Ok(self.read()?.connections)
    }

    /// How the connection list is arranged. A missing file, or one saved before groups existed, has no
    /// groups and no order.
    pub fn layout(&self) -> Result<ConnectionLayout, ConnectionStoreError> {
        Ok(self.read()?.layout())
    }

    /// The connection with `id`, if saved.
    pub fn get(&self, id: &str) -> Result<Option<ConnectionConfig>, ConnectionStoreError> {
        Ok(self.list()?.into_iter().find(|config| config.id == id))
    }

    /// Inserts `config`, or replaces the saved one with the same id (keeping its position and its group).
    pub fn save(&self, config: ConnectionConfig) -> Result<(), ConnectionStoreError> {
        let _guard = self.lock_writes();
        let mut contents = self.read()?;
        match contents
            .connections
            .iter_mut()
            .find(|saved| saved.id == config.id)
        {
            Some(saved) => *saved = config,
            None => contents.connections.push(config),
        }
        self.write(contents)
    }

    /// Replaces the arrangement of the connection list (top-level order, groups, their folding and members)
    /// with `layout`, as the list edited it.
    pub fn save_layout(&self, layout: ConnectionLayout) -> Result<(), ConnectionStoreError> {
        let _guard = self.lock_writes();
        let contents = FileContents {
            order: layout.order,
            groups: layout.groups,
            ..self.read()?
        };
        self.write(contents)
    }

    /// Puts the connection `copy_id` right after `original_id`: in the original's group, or next to it at the
    /// top level. The copy also follows the original in the saved list of connections, which is the top-level
    /// order of a file without one.
    pub fn place_copy_after(
        &self,
        original_id: &str,
        copy_id: &str,
    ) -> Result<(), ConnectionStoreError> {
        let _guard = self.lock_writes();
        let mut contents = self.read()?;
        let mut layout = contents.layout();
        layout.place_copy_after(original_id, copy_id);
        contents.order = layout.order;
        contents.groups = layout.groups;
        let copy = contents
            .connections
            .iter()
            .position(|config| config.id == copy_id)
            .map(|index| contents.connections.remove(index));
        if let Some(copy) = copy {
            let at = contents
                .connections
                .iter()
                .position(|config| config.id == original_id)
                .map_or(contents.connections.len(), |index| index + 1);
            contents.connections.insert(at, copy);
        }
        self.write(contents)
    }

    /// Appends the connections `ids` to the group named `name`, creating it as `group_id` when there is none
    /// (see [`ConnectionLayout::add_to_group_named`]).
    pub fn add_to_group_named(
        &self,
        name: &str,
        group_id: &str,
        ids: Vec<String>,
    ) -> Result<(), ConnectionStoreError> {
        let _guard = self.lock_writes();
        let mut contents = self.read()?;
        let mut layout = contents.layout();
        layout.add_to_group_named(name, group_id, ids);
        contents.order = layout.order;
        contents.groups = layout.groups;
        self.write(contents)
    }

    /// Removes the connection with `id`, and takes it out of its group and the top-level order. Deleting a
    /// missing id succeeds.
    pub fn delete(&self, id: &str) -> Result<(), ConnectionStoreError> {
        let _guard = self.lock_writes();
        let mut contents = self.read()?;
        let before = contents.connections.len();
        contents.connections.retain(|config| config.id != id);
        if contents.connections.len() == before {
            return Ok(());
        }
        let mut layout = contents.layout();
        layout.forget_connection(id);
        contents.order = layout.order;
        contents.groups = layout.groups;
        self.write(contents)
    }

    /// The whole file; a missing one is empty.
    fn read(&self) -> Result<FileContents, ConnectionStoreError> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(FileContents::default()),
            Err(error) => return Err(error.into()),
        };
        let contents: FileContents =
            serde_json::from_slice(&bytes).map_err(|_| ConnectionStoreError::Corrupt)?;
        if contents.version > FORMAT_VERSION {
            return Err(ConnectionStoreError::UnsupportedVersion {
                version: contents.version,
            });
        }
        Ok(contents)
    }

    /// The lock guards no data, only the file, so a panic in another writer leaves nothing inconsistent
    /// in memory and a poisoned lock is safe to take.
    fn lock_writes(&self) -> MutexGuard<'_, ()> {
        self.write_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes a uniquely named temp file next to the target, then renames it over, so a crash never
    /// leaves half a file. The temp file is removed if anything fails before the rename.
    fn write(&self, contents: FileContents) -> Result<(), ConnectionStoreError> {
        let dir = match self.path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };
        std::fs::create_dir_all(dir)?;

        let contents = FileContents {
            version: FORMAT_VERSION,
            ..contents
        };
        let json =
            serde_json::to_vec_pretty(&contents).map_err(|_| ConnectionStoreError::Corrupt)?;

        // Dropping a `NamedTempFile` (also the one inside a failed `persist`) deletes it.
        let mut temp = NamedTempFile::new_in(dir)?;
        temp.write_all(&json)?;
        temp.as_file().sync_all()?;
        temp.persist(&self.path).map_err(|error| error.error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{EngineKind, TlsMode};

    fn config(id: &str, name: &str) -> ConnectionConfig {
        ConnectionConfig {
            id: id.into(),
            name: name.into(),
            engine: EngineKind::Postgres,
            host: "localhost".into(),
            port: 5432,
            user: "app".into(),
            database: None,
            tls: TlsMode::default(),
            ca_file: None,
            client_certificate: None,
            secret_ref: None,
            ssh: None,
            query_timeout_seconds: None,
            read_only: false,
        }
    }

    fn store_in(dir: &tempfile::TempDir) -> ConnectionStore {
        ConnectionStore::new(dir.path().join("connections.json"))
    }

    fn group(id: &str, members: &[&str]) -> ConnectionGroup {
        ConnectionGroup {
            id: id.into(),
            name: id.to_uppercase(),
            collapsed: false,
            connection_ids: members.iter().map(|member| (*member).to_owned()).collect(),
        }
    }

    fn layout(order: Vec<LayoutEntry>, groups: Vec<ConnectionGroup>) -> ConnectionLayout {
        ConnectionLayout { order, groups }
    }

    #[test]
    fn a_file_from_before_groups_loads_with_an_empty_layout() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("connections.json");
        let saved = serde_json::json!({ "version": 1, "connections": [config("a", "Alpha")] });
        std::fs::write(&path, saved.to_string()).unwrap();

        let store = store_in(&dir);

        assert_eq!(store.list().unwrap(), vec![config("a", "Alpha")]);
        assert_eq!(store.layout().unwrap(), ConnectionLayout::default());
    }

    #[test]
    fn a_file_from_before_the_free_order_keeps_its_groups_and_has_no_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("connections.json");
        let saved = r#"{"version":1,"connections":[],"groups":[{"id":"g","name":"G"}]}"#;
        std::fs::write(&path, saved).unwrap();

        let loaded = store_in(&dir).layout().unwrap();

        assert!(loaded.order.is_empty());
        assert_eq!(
            loaded.groups,
            vec![ConnectionGroup {
                id: "g".into(),
                name: "G".into(),
                collapsed: false,
                connection_ids: Vec::new(),
            }]
        );
    }

    #[test]
    fn the_order_is_written_with_tagged_entries() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);

        store
            .save_layout(layout(
                vec![LayoutEntry::connection("a"), LayoutEntry::group("g")],
                vec![group("g", &[])],
            ))
            .unwrap();

        let bytes = std::fs::read(dir.path().join("connections.json")).unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            json["order"],
            serde_json::json!([
                { "kind": "connection", "id": "a" },
                { "kind": "group", "id": "g" }
            ])
        );
    }

    #[test]
    fn the_layout_round_trips_and_survives_connection_changes() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        store.save(config("a", "Alpha")).unwrap();
        store.save(config("b", "Beta")).unwrap();
        let saved = layout(
            vec![
                LayoutEntry::group("h"),
                LayoutEntry::connection("a"),
                LayoutEntry::group("g"),
            ],
            vec![group("g", &["b"]), group("h", &[])],
        );
        store.save_layout(saved.clone()).unwrap();

        store.save(config("b", "Renamed")).unwrap();

        assert_eq!(store.layout().unwrap(), saved);
    }

    #[test]
    fn saving_the_layout_keeps_the_connections() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        store.save(config("a", "Alpha")).unwrap();

        store
            .save_layout(layout(Vec::new(), vec![group("g", &["a"])]))
            .unwrap();

        assert_eq!(store.list().unwrap(), vec![config("a", "Alpha")]);
    }

    #[test]
    fn deleting_a_connection_takes_it_out_of_its_group_and_the_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        for id in ["a", "b", "c"] {
            store.save(config(id, id)).unwrap();
        }
        store
            .save_layout(layout(
                vec![LayoutEntry::connection("c"), LayoutEntry::group("g")],
                vec![group("g", &["a", "b"])],
            ))
            .unwrap();

        store.delete("a").unwrap();
        store.delete("c").unwrap();

        assert_eq!(
            store.layout().unwrap(),
            layout(vec![LayoutEntry::group("g")], vec![group("g", &["b"])])
        );
    }

    #[test]
    fn a_copy_joins_the_group_of_its_original_right_after_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        store
            .save_layout(layout(
                Vec::new(),
                vec![group("g", &["a", "b"]), group("h", &["c"])],
            ))
            .unwrap();

        store.place_copy_after("a", "a2").unwrap();

        assert_eq!(
            store.layout().unwrap().groups,
            vec![group("g", &["a", "a2", "b"]), group("h", &["c"])]
        );
    }

    #[test]
    fn a_copy_at_the_top_level_lands_right_after_its_original() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        for id in ["a", "b", "a2"] {
            store.save(config(id, id)).unwrap();
        }
        store
            .save_layout(layout(
                vec![
                    LayoutEntry::connection("a"),
                    LayoutEntry::group("g"),
                    LayoutEntry::connection("b"),
                ],
                vec![group("g", &[])],
            ))
            .unwrap();

        store.place_copy_after("a", "a2").unwrap();

        assert_eq!(
            store.layout().unwrap().order,
            vec![
                LayoutEntry::connection("a"),
                LayoutEntry::connection("a2"),
                LayoutEntry::group("g"),
                LayoutEntry::connection("b"),
            ]
        );
        let ids: Vec<String> = store.list().unwrap().into_iter().map(|c| c.id).collect();
        assert_eq!(ids, ["a", "a2", "b"]);
    }

    #[test]
    fn a_copy_follows_its_original_in_a_file_without_an_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        for id in ["a", "b", "a2"] {
            store.save(config(id, id)).unwrap();
        }

        store.place_copy_after("a", "a2").unwrap();

        let ids: Vec<String> = store.list().unwrap().into_iter().map(|c| c.id).collect();
        assert_eq!(ids, ["a", "a2", "b"]);
        assert_eq!(store.layout().unwrap(), ConnectionLayout::default());
    }

    #[test]
    fn missing_file_is_an_empty_list() {
        let dir = tempfile::tempdir().unwrap();

        assert!(store_in(&dir).list().unwrap().is_empty());
    }

    #[test]
    fn saved_connection_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        store.save(config("a", "Alpha")).unwrap();

        assert_eq!(store.list().unwrap(), vec![config("a", "Alpha")]);
    }

    #[test]
    fn get_finds_a_connection_by_id() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        store.save(config("a", "Alpha")).unwrap();
        store.save(config("b", "Beta")).unwrap();

        assert_eq!(store.get("b").unwrap(), Some(config("b", "Beta")));
    }

    #[test]
    fn get_of_an_unknown_id_is_none() {
        let dir = tempfile::tempdir().unwrap();

        assert_eq!(store_in(&dir).get("zzz").unwrap(), None);
    }

    #[test]
    fn saving_the_same_id_replaces_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        store.save(config("a", "Alpha")).unwrap();
        store.save(config("b", "Beta")).unwrap();
        store.save(config("a", "Renamed")).unwrap();

        assert_eq!(
            store.list().unwrap(),
            vec![config("a", "Renamed"), config("b", "Beta")]
        );
    }

    #[test]
    fn delete_removes_only_that_connection() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        store.save(config("a", "Alpha")).unwrap();
        store.save(config("b", "Beta")).unwrap();
        store.delete("a").unwrap();

        assert_eq!(store.list().unwrap(), vec![config("b", "Beta")]);
    }

    #[test]
    fn delete_of_an_unknown_id_is_ok() {
        let dir = tempfile::tempdir().unwrap();

        assert!(store_in(&dir).delete("zzz").is_ok());
    }

    #[test]
    fn corrupt_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("connections.json"), "{ not json").unwrap();

        let result = store_in(&dir).list();

        assert!(matches!(result, Err(ConnectionStoreError::Corrupt)));
    }

    #[test]
    fn saving_over_a_corrupt_file_fails_and_leaves_it_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("connections.json");
        std::fs::write(&path, "{ not json").unwrap();

        let result = store_in(&dir).save(config("a", "Alpha"));

        assert!(result.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
    }

    #[test]
    fn file_from_a_newer_version_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("connections.json");
        std::fs::write(&path, r#"{"version":99,"connections":[]}"#).unwrap();

        let result = store_in(&dir).list();

        assert!(matches!(
            result,
            Err(ConnectionStoreError::UnsupportedVersion { version: 99 })
        ));
    }

    #[test]
    fn file_records_the_format_version() {
        let dir = tempfile::tempdir().unwrap();
        store_in(&dir).save(config("a", "Alpha")).unwrap();

        let bytes = std::fs::read(dir.path().join("connections.json")).unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();

        assert_eq!(json["version"], FORMAT_VERSION);
    }

    #[test]
    fn saving_leaves_no_temp_files_behind() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        store.save(config("a", "Alpha")).unwrap();
        store.save(config("a", "Again")).unwrap();

        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();

        assert_eq!(names, vec![std::ffi::OsString::from("connections.json")]);
    }

    #[test]
    fn concurrent_saves_from_several_threads_keep_every_connection() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let ids: Vec<String> = (0..16).map(|index| format!("c{index}")).collect();

        std::thread::scope(|scope| {
            for id in &ids {
                let store = &store;
                scope.spawn(move || store.save(config(id, "Concurrent")).unwrap());
            }
        });

        let mut saved: Vec<String> = store
            .list()
            .unwrap()
            .into_iter()
            .map(|config| config.id)
            .collect();
        saved.sort();
        let mut expected = ids.clone();
        expected.sort();
        assert_eq!(saved, expected);
    }

    #[test]
    fn save_creates_missing_parent_directories() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConnectionStore::new(dir.path().join("nested/deeper/connections.json"));

        store.save(config("a", "Alpha")).unwrap();

        assert_eq!(store.list().unwrap().len(), 1);
    }
}
