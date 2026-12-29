use serde::{Deserialize, Serialize};

/// Where the rows of a file go. File columns are named as the preview names them; a file column that is
/// not listed is not imported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ImportTarget {
    /// A table that exists. `schema` is the schema, or the database in MySQL.
    ExistingTable {
        schema: String,
        table: String,
        columns: Vec<ColumnMapping>,
    },
    /// A table created for the import, with every column nullable. If the import fails, it does not stay.
    NewTable {
        schema: String,
        table: String,
        columns: Vec<NewTableColumn>,
        /// The primary key columns (by their new names), in key order; none for a table without one.
        #[serde(default)]
        primary_key: Vec<String>,
    },
}

/// A file column and the table column it goes into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnMapping {
    pub source: String,
    pub target: String,
}

/// A file column and the column it becomes in a new table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTableColumn {
    pub source: String,
    pub name: String,
    /// SQL as the user wrote it or accepted it from the preview (`bigint`, `decimal(6,2)`).
    pub data_type: String,
}

impl ImportTarget {
    pub fn schema(&self) -> &str {
        match self {
            Self::ExistingTable { schema, .. } | Self::NewTable { schema, .. } => schema,
        }
    }

    pub fn table(&self) -> &str {
        match self {
            Self::ExistingTable { table, .. } | Self::NewTable { table, .. } => table,
        }
    }
}
