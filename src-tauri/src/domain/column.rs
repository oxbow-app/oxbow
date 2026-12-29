use serde::{Deserialize, Serialize};

/// A column of a result set or a table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnMeta {
    pub name: String,
    /// The engine's own type name (`int4`, `varchar`, `timestamptz`), shown next to the column header.
    pub type_name: String,
    /// `None` when the engine does not report nullability (most query results).
    pub nullable: Option<bool>,
    pub is_primary_key: bool,
    /// The table column a result column reads, when the engine can tell; `None` for computed values and when
    /// the driver did not look (see `BatchSink::wants_sources`). Backend only: the frontend never gets it.
    #[serde(skip)]
    pub source: Option<ColumnSource>,
}

/// The table column behind a result column, by name. A column read through a view names the view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnSource {
    /// The schema, or the database in engines where that is the namespace (MySQL).
    pub schema: String,
    pub table: String,
    pub column: String,
}
