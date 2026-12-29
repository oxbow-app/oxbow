use serde::{Deserialize, Serialize};

/// The browsable structure of a connection, as shown in the sidebar. Columns load on demand.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct SchemaTree {
    pub schemas: Vec<SchemaNode>,
}

/// One database of the server, as the switcher lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseInfo {
    pub name: String,
    /// Maintenance databases the engine ships with (MySQL's `mysql`, `sys`, ...); the UI lists them last.
    pub is_system: bool,
    /// The database the session is connected to (or has selected).
    pub is_current: bool,
}

/// A PostgreSQL schema or a MySQL database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SchemaNode {
    pub name: String,
    pub tables: Vec<TableNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TableNode {
    pub name: String,
    pub kind: TableKind,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TableKind {
    #[default]
    Table,
    View,
    MaterializedView,
}
