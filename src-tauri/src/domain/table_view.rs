use serde::{Deserialize, Serialize};

/// Which way one sort key orders its column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortDirection {
    Asc,
    Desc,
}

/// One key of an `ORDER BY`, by column name; checked against the table's columns before it reaches SQL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortKey {
    pub column: String,
    pub direction: SortDirection,
}

/// How a table tab shows its table: the user's sort keys, most significant first, and a free-text `WHERE`
/// condition. The default is the whole table in primary key order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TableView {
    pub sort: Vec<SortKey>,
    /// User SQL, placed inside `WHERE (...)`; blank means no filter.
    pub filter: Option<String>,
}
