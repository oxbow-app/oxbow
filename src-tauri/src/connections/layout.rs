use serde::{Deserialize, Serialize};

use crate::connections::ConnectionGroup;

/// How the connection list is arranged: its top level in order, and the groups.
///
/// `order` names the top-level items (connections in no group, and groups) in the order the user left them.
/// It is empty in files saved before the list had a free order, and it can miss items or name ones that no
/// longer exist: the list puts what it misses at the end (the connections, then the groups, so an older file
/// shows its groups after the connections in none) and skips the rest.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionLayout {
    #[serde(default)]
    pub order: Vec<LayoutEntry>,
    #[serde(default)]
    pub groups: Vec<ConnectionGroup>,
}

/// One top-level item of the connection list. The kind keeps a connection and a group apart even if their
/// ids were ever equal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutEntry {
    pub kind: LayoutEntryKind,
    pub id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayoutEntryKind {
    Connection,
    Group,
}

impl LayoutEntry {
    pub fn connection(id: &str) -> Self {
        Self {
            kind: LayoutEntryKind::Connection,
            id: id.to_owned(),
        }
    }

    #[cfg(test)]
    pub fn group(id: &str) -> Self {
        Self {
            kind: LayoutEntryKind::Group,
            id: id.to_owned(),
        }
    }

    fn is_connection(&self, id: &str) -> bool {
        self.kind == LayoutEntryKind::Connection && self.id == id
    }
}

impl ConnectionLayout {
    /// Puts `copy_id` right after `original_id`: in the original's group, or in the top-level order when the
    /// original is listed there. Nothing changes when the original is in neither.
    pub fn place_copy_after(&mut self, original_id: &str, copy_id: &str) {
        if let Some(group) = self
            .groups
            .iter_mut()
            .find(|group| group.connection_ids.iter().any(|id| id == original_id))
        {
            let at = group
                .connection_ids
                .iter()
                .position(|id| id == original_id)
                .map_or(group.connection_ids.len(), |index| index + 1);
            group.connection_ids.insert(at, copy_id.to_owned());
            return;
        }
        let Some(index) = self
            .order
            .iter()
            .position(|entry| entry.is_connection(original_id))
        else {
            return;
        };
        self.order
            .insert(index + 1, LayoutEntry::connection(copy_id));
    }

    /// Appends `ids` to the group named `name`, or to a new group `group_id` of that name at the end of the
    /// list when there is none.
    pub fn add_to_group_named(&mut self, name: &str, group_id: &str, ids: Vec<String>) {
        if let Some(group) = self.groups.iter_mut().find(|group| group.name == name) {
            group.connection_ids.extend(ids);
            return;
        }
        self.groups.push(ConnectionGroup {
            id: group_id.to_owned(),
            name: name.to_owned(),
            collapsed: false,
            connection_ids: ids,
        });
        // A file without an order lists the groups after the connections anyway.
        if !self.order.is_empty() {
            self.order.push(LayoutEntry {
                kind: LayoutEntryKind::Group,
                id: group_id.to_owned(),
            });
        }
    }

    /// Takes the connection `id` out of its group and out of the top-level order.
    pub fn forget_connection(&mut self, id: &str) {
        for group in &mut self.groups {
            group.connection_ids.retain(|member| member != id);
        }
        self.order.retain(|entry| !entry.is_connection(id));
    }
}
