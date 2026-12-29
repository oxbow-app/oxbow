use serde::{Deserialize, Serialize};

use crate::domain::ReferentialAction;

/// A column as a schema change defines it.
///
/// `data_type` and `default` are SQL as the user wrote them (`varchar(40)`, `now()`, `'new'`). MySQL's
/// `MODIFY COLUMN` restates the whole column, and PostgreSQL's `TYPE` resets the collation, so what the diagram
/// does not edit comes along to be kept: `on_update` (MySQL only) and `collation`. `auto_increment` is MySQL's
/// `AUTO_INCREMENT` or a PostgreSQL identity; `comment` goes in the definition in MySQL and in `COMMENT ON
/// COLUMN` in PostgreSQL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnDef {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    pub default: Option<String>,
    #[serde(default)]
    pub auto_increment: bool,
    #[serde(default)]
    pub on_update: Option<String>,
    #[serde(default)]
    pub comment: Option<String>,
    /// Unquoted (`C`, `utf8mb4_bin`); left out of the SQL when the type takes none.
    #[serde(default)]
    pub collation: Option<String>,
}

/// One change to the structure of a schema. Tables are named without their schema: every change of a batch
/// applies to the schema the diagram shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SchemaChange {
    CreateTable {
        table: String,
        columns: Vec<ColumnDef>,
        /// The primary key columns, in key order; none for a table without one.
        #[serde(default)]
        primary_key: Vec<String>,
    },
    RenameTable {
        table: String,
        new_name: String,
    },
    DropTable {
        table: String,
    },
    /// Sets the table's comment; `None` (or empty) removes it.
    SetTableComment {
        table: String,
        comment: Option<String>,
    },
    AddColumn {
        table: String,
        column: ColumnDef,
    },
    RenameColumn {
        table: String,
        column: String,
        new_name: String,
    },
    DropColumn {
        table: String,
        column: String,
    },
    /// Changes the type, nullability or default of `before.name` to what `after` says (same name: renaming
    /// is `RenameColumn`).
    AlterColumn {
        table: String,
        before: ColumnDef,
        after: ColumnDef,
    },
    AddForeignKey {
        table: String,
        /// `<table>_<columns>_fkey` when left out.
        name: Option<String>,
        columns: Vec<String>,
        referenced_table: String,
        /// Paired with `columns` by position.
        referenced_columns: Vec<String>,
        on_update: ReferentialAction,
        on_delete: ReferentialAction,
    },
    DropForeignKey {
        table: String,
        name: String,
    },
    CreateIndex {
        table: String,
        /// `<table>_<columns>_idx` (`_key` when unique) when left out.
        name: Option<String>,
        columns: Vec<String>,
        unique: bool,
    },
    DropIndex {
        table: String,
        name: String,
    },
}
