use serde::{Deserialize, Serialize};

use crate::domain::Cell;

/// The table the changes apply to. `schema` is `None` for an unqualified name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableRef {
    pub schema: Option<String>,
    pub table: String,
}

/// One pending edit from the grid. `key` holds the primary key columns and their current values.
///
/// On the wire each `(column, value)` pair is a two-element array, `["id", { "type": "int", "value": 1 }]`,
/// and the variant is the `kind` tag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PendingChange {
    Update {
        key: Vec<(String, Cell)>,
        set: Vec<(String, Cell)>,
        /// Columns set back to their default (`SET "col" = DEFAULT`); none when left out.
        #[serde(default)]
        defaults: Vec<String>,
    },
    Insert {
        values: Vec<(String, Cell)>,
    },
    Delete {
        key: Vec<(String, Cell)>,
    },
}

/// A parameterized statement: `sql` holds only placeholders, `params` the values in placeholder order.
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub sql: String,
    pub params: Vec<Cell>,
}
