//! A whole schema at once, for the diagram: every table and view with its columns, primary key and indexes,
//! and the foreign keys between them. Engine-neutral, made of the same parts as [`TableStructure`]
//! (`super::TableStructure`), which describes one relation in full.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{ForeignKey, PrimaryKey, StructureColumn, TableIndex, TableKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaDiagram {
    pub schema: String,
    /// Sorted by name.
    pub tables: Vec<DiagramTable>,
    /// Every foreign key declared on a table of the schema, including ones that point at another schema.
    /// Sorted by table, then name.
    pub foreign_keys: Vec<ForeignKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagramTable {
    pub name: String,
    pub kind: TableKind,
    pub comment: Option<String>,
    /// In definition order.
    pub columns: Vec<StructureColumn>,
    pub primary_key: Option<PrimaryKey>,
    /// Every index, the one backing the primary key included. Sorted by name.
    pub indexes: Vec<TableIndex>,
}

/// Where the user left the tables of one schema's diagram, by table name. Tables without a position are
/// placed by the automatic layout.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagramLayout {
    pub positions: BTreeMap<String, TablePosition>,
}

/// The top left corner of a table in the diagram, in diagram units (pixels at 100 % zoom).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TablePosition {
    pub x: f64,
    pub y: f64,
}
