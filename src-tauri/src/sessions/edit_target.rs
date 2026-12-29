//! Whether an editor result can be edited in the grid, like a table tab: a plain read whose columns all come
//! from one table, with that table's primary key among them.

use std::collections::HashSet;

use serde::Serialize;

use crate::domain::{ColumnMeta, EngineKind};
use crate::sql::{StatementKind, classify_statement};

/// The table an editable result writes back to, and how its columns map to the table's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditTarget {
    pub schema: String,
    pub table: String,
    /// The table column behind each result column, in result order.
    pub columns: Vec<String>,
    /// The result columns that hold the primary key; grid edits find a row by them.
    pub key_columns: Vec<String>,
}

/// The table `sql`'s result can be edited in, or `None`. Every column must read a column of the same
/// table (a computed value, a join or a column shown twice makes the result read-only), and at least one
/// must be in its primary key. A key column left out of the result is caught when saving: a change that
/// does not hit exactly one row is rolled back.
pub fn edit_target(engine: EngineKind, sql: &str, columns: &[ColumnMeta]) -> Option<EditTarget> {
    if classify_statement(engine, sql) != Ok(StatementKind::Read) {
        return None;
    }
    let first = columns.first()?.source.as_ref()?;
    let mut names = HashSet::new();
    let mut sources = HashSet::new();
    let mut table_columns = Vec::with_capacity(columns.len());
    for column in columns {
        let source = column.source.as_ref()?;
        let same_table = source.schema == first.schema && source.table == first.table;
        if !same_table || !names.insert(&column.name) || !sources.insert(&source.column) {
            return None;
        }
        table_columns.push(source.column.clone());
    }
    let key_columns: Vec<String> = columns
        .iter()
        .filter(|column| column.is_primary_key)
        .map(|column| column.name.clone())
        .collect();
    if key_columns.is_empty() {
        return None;
    }
    Some(EditTarget {
        schema: first.schema.clone(),
        table: first.table.clone(),
        columns: table_columns,
        key_columns,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ColumnSource;

    const PG: EngineKind = EngineKind::Postgres;

    fn column(name: &str, table: &str, source: &str, key: bool) -> ColumnMeta {
        ColumnMeta {
            name: name.into(),
            type_name: "text".into(),
            nullable: None,
            is_primary_key: key,
            source: Some(ColumnSource {
                schema: "public".into(),
                table: table.into(),
                column: source.into(),
            }),
        }
    }

    fn computed(name: &str) -> ColumnMeta {
        ColumnMeta {
            source: None,
            is_primary_key: false,
            ..column(name, "", "", false)
        }
    }

    #[test]
    fn a_select_from_one_table_with_its_key_is_editable_with_aliases_mapped() {
        let columns = [
            column("id", "people", "id", true),
            column("full_name", "people", "name", false),
        ];

        let target = edit_target(PG, "SELECT id, name AS full_name FROM people", &columns).unwrap();

        assert_eq!(target.table, "people");
        assert_eq!(target.schema, "public");
        assert_eq!(target.columns, ["id", "name"]);
        assert_eq!(target.key_columns, ["id"]);
    }

    #[test]
    fn a_result_without_the_key_is_read_only() {
        let columns = [column("name", "people", "name", false)];

        assert_eq!(edit_target(PG, "SELECT name FROM people", &columns), None);
    }

    #[test]
    fn a_computed_column_a_join_or_a_repeated_column_makes_it_read_only() {
        let id = column("id", "people", "id", true);
        let cases: [(&str, Vec<ColumnMeta>); 3] = [
            (
                "SELECT id, upper(name) FROM people",
                vec![id.clone(), computed("upper")],
            ),
            (
                "SELECT p.id, o.total FROM people p JOIN orders o ON o.person = p.id",
                vec![id.clone(), column("total", "orders", "total", false)],
            ),
            (
                "SELECT id, id AS again FROM people",
                vec![id.clone(), column("again", "people", "id", true)],
            ),
        ];

        for (sql, columns) in cases {
            assert_eq!(edit_target(PG, sql, &columns), None, "{sql}");
        }
    }

    #[test]
    fn only_a_plain_read_is_editable() {
        let columns = [column("id", "people", "id", true)];

        assert_eq!(
            edit_target(PG, "DELETE FROM people RETURNING id", &columns),
            None
        );
        assert_eq!(
            edit_target(PG, "SELECT id FROM people FOR UPDATE", &columns),
            None
        );
    }
}
