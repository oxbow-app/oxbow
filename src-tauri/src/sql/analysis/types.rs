//! What the editor sends to check a script, and what comes back. Spans are UTF-16 code units, as everywhere
//! the editor is involved.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::sql::Utf16Span;

/// The schema the editor knows: every schema with the names of its tables and views, and the columns of the
/// tables it has loaded so far. Columns of other tables are asked for in [`ScriptCheck::columns_needed`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub schemas: HashMap<String, Vec<String>>,
    pub columns: Vec<TableColumns>,
}

/// The column names of one table or view of the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableColumns {
    pub schema: String,
    pub table: String,
    pub columns: Vec<String>,
}

/// A catalog table, by its real name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct CatalogTable {
    pub schema: String,
    pub table: String,
}

/// The errors found in a script before running it, and the tables whose columns would let it check more.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptCheck {
    pub diagnostics: Vec<SqlDiagnostic>,
    /// Tables whose columns the catalog did not carry. Checking again with them may find more errors.
    pub columns_needed: Vec<CatalogTable>,
}

/// One error and where it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SqlDiagnostic {
    pub span: Utf16Span,
    pub problem: SqlProblem,
}

/// What is wrong. The editor words the message; names are as the script writes them, unquoted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SqlProblem {
    UnterminatedString,
    UnterminatedQuotedName,
    UnterminatedComment,
    UnclosedParenthesis,
    UnopenedParenthesis,
    /// The first word of a statement is no statement of any engine.
    UnknownStatement {
        word: String,
    },
    UnknownSchema {
        schema: String,
    },
    UnknownTable {
        schema: Option<String>,
        table: String,
    },
    /// `tables` are the names (or aliases) of the tables the column was looked for in.
    UnknownColumn {
        column: String,
        tables: Vec<String>,
    },
    /// A `name.column` whose `name` is no table or alias of the query.
    UnknownQualifier {
        name: String,
    },
}
