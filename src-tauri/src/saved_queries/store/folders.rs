//! The folders of each connection's saved queries: creating, renaming, folding and deleting them, moving a query
//! in or out of one, and the user's own order of folders and queries.

use std::collections::BTreeMap;

use crate::saved_queries::{QueryFolder, SavedQuery};

use super::{SavedQueryError, SavedQueryStore, find_mut};

impl SavedQueryStore {
    /// The folders of `connection_id`, in the order they were created. A missing file has none.
    pub fn folders(&self, connection_id: &str) -> Result<Vec<QueryFolder>, SavedQueryError> {
        Ok(self
            .read_all()?
            .query_folders
            .remove(connection_id)
            .unwrap_or_default())
    }

    /// Creates an unfolded folder named `name` (trimmed, non-empty) for `connection_id`, after its others.
    pub fn create_folder(
        &self,
        connection_id: &str,
        name: &str,
        now_ms: u64,
    ) -> Result<QueryFolder, SavedQueryError> {
        let name = valid_folder_name(name)?;
        let _guard = self.lock_writes();
        let mut contents = self.read_all()?;
        let id = fresh_folder_id(&contents.query_folders, now_ms);
        let folder = QueryFolder {
            id,
            name,
            collapsed: false,
        };
        contents
            .query_folders
            .entry(connection_id.to_owned())
            .or_default()
            .push(folder.clone());
        self.write(contents)?;
        Ok(folder)
    }

    /// Gives the folder `id` of `connection_id` a new (trimmed, non-empty) name.
    pub fn rename_folder(
        &self,
        connection_id: &str,
        id: &str,
        name: &str,
    ) -> Result<QueryFolder, SavedQueryError> {
        let name = valid_folder_name(name)?;
        let _guard = self.lock_writes();
        let mut contents = self.read_all()?;
        let folder = folder_mut(&mut contents.query_folders, connection_id, id)?;
        folder.name = name;
        let folder = folder.clone();
        self.write(contents)?;
        Ok(folder)
    }

    /// Remembers whether the folder `id` of `connection_id` is folded. Nothing is written when it already is.
    pub fn set_folder_collapsed(
        &self,
        connection_id: &str,
        id: &str,
        collapsed: bool,
    ) -> Result<(), SavedQueryError> {
        let _guard = self.lock_writes();
        let mut contents = self.read_all()?;
        let folder = folder_mut(&mut contents.query_folders, connection_id, id)?;
        if folder.collapsed == collapsed {
            return Ok(());
        }
        folder.collapsed = collapsed;
        self.write(contents)
    }

    /// Removes the folder `id` of `connection_id`. Its queries are kept, loose. Deleting a missing folder
    /// succeeds.
    pub fn delete_folder(&self, connection_id: &str, id: &str) -> Result<(), SavedQueryError> {
        let _guard = self.lock_writes();
        let mut contents = self.read_all()?;
        let Some(folders) = contents.query_folders.get_mut(connection_id) else {
            return Ok(());
        };
        let before = folders.len();
        folders.retain(|folder| folder.id != id);
        if folders.len() == before {
            return Ok(());
        }
        if folders.is_empty() {
            contents.query_folders.remove(connection_id);
        }
        for query in &mut contents.queries {
            if query.connection_id == connection_id && query.folder_id.as_deref() == Some(id) {
                query.folder_id = None;
            }
        }
        self.write(contents)
    }

    /// Puts the query `id` of `connection_id` in the folder `folder_id` (which must exist), or leaves it loose
    /// with `None`. Its name, SQL and last save are kept.
    pub fn move_query(
        &self,
        connection_id: &str,
        id: &str,
        folder_id: Option<&str>,
    ) -> Result<SavedQuery, SavedQueryError> {
        let _guard = self.lock_writes();
        let mut contents = self.read_all()?;
        if let Some(folder_id) = folder_id {
            ensure_folder(&contents.query_folders, connection_id, folder_id)?;
        }
        let query = find_mut(&mut contents.queries, connection_id, id)?;
        if query.folder_id.as_deref() == folder_id {
            return Ok(query.clone());
        }
        query.folder_id = folder_id.map(str::to_owned);
        let query = query.clone();
        self.write(contents)?;
        Ok(query)
    }

    /// The user's own order of `connection_id`'s folders and queries, by id; empty until one is saved. It can
    /// miss ids or name deleted ones.
    pub fn order(&self, connection_id: &str) -> Result<Vec<String>, SavedQueryError> {
        Ok(self
            .read_all()?
            .query_order
            .remove(connection_id)
            .unwrap_or_default())
    }

    /// Replaces the order of `connection_id`'s folders and queries.
    pub fn save_order(
        &self,
        connection_id: &str,
        order: Vec<String>,
    ) -> Result<(), SavedQueryError> {
        let _guard = self.lock_writes();
        let mut contents = self.read_all()?;
        contents.query_order.insert(connection_id.to_owned(), order);
        self.write(contents)
    }
}

/// Fails unless `connection_id` has a folder `id`.
pub(super) fn ensure_folder(
    folders: &BTreeMap<String, Vec<QueryFolder>>,
    connection_id: &str,
    id: &str,
) -> Result<(), SavedQueryError> {
    let exists = folders
        .get(connection_id)
        .is_some_and(|folders| folders.iter().any(|folder| folder.id == id));
    if exists {
        return Ok(());
    }
    Err(SavedQueryError::QueryFolderNotFound { id: id.to_owned() })
}

fn folder_mut<'a>(
    folders: &'a mut BTreeMap<String, Vec<QueryFolder>>,
    connection_id: &str,
    id: &str,
) -> Result<&'a mut QueryFolder, SavedQueryError> {
    folders
        .get_mut(connection_id)
        .and_then(|folders| folders.iter_mut().find(|folder| folder.id == id))
        .ok_or_else(|| SavedQueryError::QueryFolderNotFound { id: id.to_owned() })
}

fn valid_folder_name(name: &str) -> Result<String, SavedQueryError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(SavedQueryError::EmptyFolderName);
    }
    Ok(trimmed.to_owned())
}

/// `f<millis in hex>`, with a `-<n>` suffix when several folders are created in the same millisecond.
fn fresh_folder_id(folders: &BTreeMap<String, Vec<QueryFolder>>, now_ms: u64) -> String {
    let base = format!("f{now_ms:x}");
    let taken = |candidate: &str| {
        folders
            .values()
            .flatten()
            .any(|folder| folder.id == candidate)
    };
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
    use crate::saved_queries::QueryDraft;

    fn store_in(dir: &tempfile::TempDir) -> SavedQueryStore {
        SavedQueryStore::new(dir.path().join("saved-queries.json"))
    }

    fn draft<'a>(
        connection_id: &'a str,
        name: &'a str,
        folder_id: Option<&'a str>,
    ) -> QueryDraft<'a> {
        QueryDraft {
            connection_id,
            id: None,
            name,
            sql: "select 1",
            folder_id,
        }
    }

    #[test]
    fn a_connection_without_folders_has_none() {
        let dir = tempfile::tempdir().unwrap();

        assert!(store_in(&dir).folders("c1").unwrap().is_empty());
    }

    #[test]
    fn created_folders_are_listed_per_connection_in_creation_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let first = store.create_folder("c1", " Reports ", 1).unwrap();
        store.create_folder("c2", "Other", 2).unwrap();
        let second = store.create_folder("c1", "Fixes", 3).unwrap();

        assert_eq!(
            first,
            QueryFolder {
                id: "f1".into(),
                name: "Reports".into(),
                collapsed: false,
            }
        );
        assert_eq!(store.folders("c1").unwrap(), vec![first, second]);
    }

    #[test]
    fn folders_created_in_the_same_millisecond_get_distinct_ids() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let first = store.create_folder("c1", "A", 7).unwrap();
        let second = store.create_folder("c2", "B", 7).unwrap();

        assert_ne!(first.id, second.id);
    }

    #[test]
    fn a_blank_folder_name_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);

        assert!(matches!(
            store.create_folder("c1", "  ", 1),
            Err(SavedQueryError::EmptyFolderName)
        ));
        let folder = store.create_folder("c1", "A", 1).unwrap();
        assert!(matches!(
            store.rename_folder("c1", &folder.id, ""),
            Err(SavedQueryError::EmptyFolderName)
        ));
    }

    #[test]
    fn rename_changes_the_folder_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let folder = store.create_folder("c1", "A", 1).unwrap();

        let renamed = store.rename_folder("c1", &folder.id, "Monthly").unwrap();

        assert_eq!(renamed.name, "Monthly");
        assert_eq!(store.folders("c1").unwrap(), vec![renamed]);
    }

    #[test]
    fn a_folder_of_another_connection_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let folder = store.create_folder("c1", "A", 1).unwrap();

        assert!(matches!(
            store.rename_folder("c2", &folder.id, "B"),
            Err(SavedQueryError::QueryFolderNotFound { .. })
        ));
    }

    #[test]
    fn folding_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let folder = store.create_folder("c1", "A", 1).unwrap();

        store.set_folder_collapsed("c1", &folder.id, true).unwrap();

        assert!(store.folders("c1").unwrap()[0].collapsed);
    }

    #[test]
    fn a_new_query_goes_in_the_drafts_folder() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let folder = store.create_folder("c1", "A", 1).unwrap();

        let saved = store.save(draft("c1", "Q", Some(&folder.id)), 2).unwrap();

        assert_eq!(saved.folder_id, Some(folder.id));
    }

    #[test]
    fn a_new_query_in_a_missing_folder_is_not_saved() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);

        assert!(matches!(
            store.save(draft("c1", "Q", Some("f9")), 2),
            Err(SavedQueryError::QueryFolderNotFound { .. })
        ));
        assert!(store.list("c1").unwrap().is_empty());
    }

    #[test]
    fn saving_an_existing_query_keeps_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let folder = store.create_folder("c1", "A", 1).unwrap();
        let saved = store.save(draft("c1", "Q", Some(&folder.id)), 2).unwrap();

        let replaced = store
            .save(
                QueryDraft {
                    id: Some(&saved.id),
                    ..draft("c1", "Q", None)
                },
                3,
            )
            .unwrap();

        assert_eq!(replaced.folder_id, Some(folder.id));
    }

    #[test]
    fn moving_a_query_puts_it_in_a_folder_and_back_out() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let folder = store.create_folder("c1", "A", 1).unwrap();
        let saved = store.save(draft("c1", "Q", None), 2).unwrap();

        let moved = store.move_query("c1", &saved.id, Some(&folder.id)).unwrap();
        assert_eq!(moved.folder_id.as_deref(), Some(folder.id.as_str()));
        assert_eq!(moved.updated_at_ms, 2);

        let loose = store.move_query("c1", &saved.id, None).unwrap();
        assert_eq!(loose.folder_id, None);
        assert_eq!(store.list("c1").unwrap(), vec![loose]);
    }

    #[test]
    fn moving_into_a_missing_folder_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let saved = store.save(draft("c1", "Q", None), 2).unwrap();

        assert!(matches!(
            store.move_query("c1", &saved.id, Some("f9")),
            Err(SavedQueryError::QueryFolderNotFound { .. })
        ));
    }

    #[test]
    fn deleting_a_folder_leaves_its_queries_loose() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        let folder = store.create_folder("c1", "A", 1).unwrap();
        let kept = store.create_folder("c1", "B", 2).unwrap();
        store
            .save(draft("c1", "In A", Some(&folder.id)), 3)
            .unwrap();
        store.save(draft("c1", "In B", Some(&kept.id)), 4).unwrap();

        store.delete_folder("c1", &folder.id).unwrap();

        assert_eq!(store.folders("c1").unwrap(), vec![kept.clone()]);
        let folders: Vec<Option<String>> = store
            .list("c1")
            .unwrap()
            .into_iter()
            .map(|query| query.folder_id)
            .collect();
        assert_eq!(folders, vec![None, Some(kept.id)]);
    }

    #[test]
    fn deleting_a_missing_folder_is_ok() {
        let dir = tempfile::tempdir().unwrap();

        store_in(&dir).delete_folder("c1", "f9").unwrap();
    }

    #[test]
    fn a_file_written_before_folders_reads_every_query_as_loose() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("saved-queries.json");
        std::fs::write(
            &path,
            r#"{"version":1,"queries":[{"id":"q1","connectionId":"c1","name":"Q","sql":"","updatedAtMs":1}]}"#,
        )
        .unwrap();
        let store = SavedQueryStore::new(path);

        assert_eq!(store.list("c1").unwrap()[0].folder_id, None);
        assert!(store.folders("c1").unwrap().is_empty());
        assert!(store.order("c1").unwrap().is_empty());
    }

    #[test]
    fn the_order_is_kept_per_connection_and_survives_other_writes() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(&dir);
        store
            .save_order("c1", vec!["q1".into(), "f1".into()])
            .unwrap();
        store.save_order("c2", vec!["q9".into()]).unwrap();
        store.create_folder("c1", "A", 1).unwrap();
        store
            .save_order("c1", vec!["f1".into(), "q1".into()])
            .unwrap();

        let reopened = store_in(&dir);
        assert_eq!(reopened.order("c1").unwrap(), vec!["f1", "q1"]);
        assert_eq!(reopened.order("c2").unwrap(), vec!["q9"]);
    }
}
