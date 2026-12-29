//! The sidebar structure, read from `information_schema`. In MySQL a schema is a database; `SCHEMATA` and
//! `TABLES` already show only what the user has some privilege on.

use std::collections::BTreeMap;

use async_trait::async_trait;
use mysql_async::prelude::{FromValue, Queryable};
use mysql_async::{Error, Row};

use crate::domain::{ColumnMeta, DriverError, SchemaNode, SchemaTree, TableKind, TableNode};
use crate::drivers::SchemaIntrospector;

use super::errors::{self, Phase};
use super::session::MySqlSession;

/// System databases hidden from the sidebar.
pub(super) const HIDDEN_SCHEMAS: [&str; 4] =
    ["mysql", "sys", "performance_schema", "information_schema"];

/// Every visible database with its tables and views. Databases without tables still get a row (with NULL
/// table columns) so they show up empty.
const SCHEMA_SQL: &str = r"
SELECT s.SCHEMA_NAME, t.TABLE_NAME, t.TABLE_TYPE
FROM information_schema.SCHEMATA s
LEFT JOIN information_schema.TABLES t ON t.TABLE_SCHEMA = s.SCHEMA_NAME
WHERE s.SCHEMA_NAME NOT IN (?, ?, ?, ?)
";

/// The columns of one table or view in definition order. `COLUMN_KEY = 'PRI'` is not used for the key:
/// MySQL also shows a `UNIQUE NOT NULL` index as `PRI` when the table has no primary key.
const COLUMNS_SQL: &str = r"
SELECT c.COLUMN_NAME, c.COLUMN_TYPE, c.IS_NULLABLE = 'YES',
       EXISTS (
         SELECT 1 FROM information_schema.STATISTICS k
         WHERE k.TABLE_SCHEMA = c.TABLE_SCHEMA AND k.TABLE_NAME = c.TABLE_NAME
           AND k.COLUMN_NAME = c.COLUMN_NAME AND k.INDEX_NAME = 'PRIMARY'
       )
FROM information_schema.COLUMNS c
WHERE c.TABLE_SCHEMA = ? AND c.TABLE_NAME = ?
ORDER BY c.ORDINAL_POSITION
";

/// `ER_NO_SUCH_TABLE`'s SQLSTATE. Every MySQL table has at least one column, so no columns means no table.
const SQLSTATE_NO_SUCH_TABLE: &str = "42S02";

/// One row of `SCHEMA_SQL`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RelationRow {
    schema: String,
    table: Option<String>,
    table_type: Option<String>,
}

#[async_trait]
impl SchemaIntrospector for MySqlSession {
    async fn schema(&self) -> Result<SchemaTree, DriverError> {
        let rows: Vec<Row> = self
            .conn
            .lock()
            .await
            .exec(SCHEMA_SQL, HIDDEN_SCHEMAS.to_vec())
            .await
            .map_err(session_error)?;
        let relations = rows
            .into_iter()
            .map(|mut row| {
                Ok(RelationRow {
                    schema: take(&mut row, 0)?,
                    table: take(&mut row, 1)?,
                    table_type: take(&mut row, 2)?,
                })
            })
            .collect::<Result<Vec<_>, DriverError>>()?;
        Ok(build_tree(relations))
    }

    async fn columns(&self, schema: &str, table: &str) -> Result<Vec<ColumnMeta>, DriverError> {
        let rows: Vec<Row> = self
            .conn
            .lock()
            .await
            .exec(COLUMNS_SQL, (schema, table))
            .await
            .map_err(session_error)?;
        let columns = rows
            .into_iter()
            .map(|mut row| {
                Ok(ColumnMeta {
                    name: take(&mut row, 0)?,
                    type_name: take(&mut row, 1)?,
                    nullable: Some(take::<i64>(&mut row, 2)? != 0),
                    is_primary_key: take::<i64>(&mut row, 3)? != 0,
                    source: None,
                })
            })
            .collect::<Result<Vec<_>, DriverError>>()?;
        if columns.is_empty() {
            return Err(no_such_table(schema, table));
        }
        Ok(columns)
    }
}

pub(super) fn session_error(error: Error) -> DriverError {
    errors::map_error(&error, Phase::Session)
}

/// Takes column `index` out of a catalog row as `T`; a value of another type is a driver bug, reported as a
/// query error rather than a panic.
pub(super) fn take<T: FromValue>(row: &mut Row, index: usize) -> Result<T, DriverError> {
    match row.take_opt::<T, usize>(index) {
        Some(Ok(value)) => Ok(value),
        Some(Err(error)) => Err(DriverError::Query {
            message: format!("unexpected catalog value in column {index}: {error}"),
            code: None,
        }),
        None => Err(DriverError::Query {
            message: format!("the catalog query has no column {index}"),
            code: None,
        }),
    }
}

pub(super) fn no_such_table(schema: &str, table: &str) -> DriverError {
    DriverError::Query {
        message: format!("{schema}.{table} does not exist"),
        code: Some(SQLSTATE_NO_SUCH_TABLE.to_owned()),
    }
}

/// Groups table rows by database. Databases and their tables are sorted by name (byte order, so the result
/// does not depend on the server's collation).
fn build_tree(rows: Vec<RelationRow>) -> SchemaTree {
    let mut schemas: BTreeMap<String, Vec<TableNode>> = BTreeMap::new();
    for row in rows {
        let tables = schemas.entry(row.schema).or_default();
        let (Some(name), Some(table_type)) = (row.table, row.table_type) else {
            continue;
        };
        let Some(kind) = table_kind(&table_type) else {
            continue;
        };
        tables.push(TableNode { name, kind });
    }
    let schemas = schemas
        .into_iter()
        .map(|(name, mut tables)| {
            tables.sort_by(|left, right| left.name.cmp(&right.name));
            SchemaNode { name, tables }
        })
        .collect();
    SchemaTree { schemas }
}

/// `SYSTEM VIEW` only appears in `information_schema`, which is hidden.
fn table_kind(table_type: &str) -> Option<TableKind> {
    match table_type {
        "BASE TABLE" => Some(TableKind::Table),
        "VIEW" => Some(TableKind::View),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{RelationRow, build_tree, no_such_table, table_kind};
    use crate::domain::{DriverError, SchemaNode, SchemaTree, TableKind, TableNode};

    fn row(schema: &str, table: Option<(&str, &str)>) -> RelationRow {
        RelationRow {
            schema: schema.to_owned(),
            table: table.map(|(name, _)| name.to_owned()),
            table_type: table.map(|(_, kind)| kind.to_owned()),
        }
    }

    fn table(name: &str, kind: TableKind) -> TableNode {
        TableNode {
            name: name.to_owned(),
            kind,
        }
    }

    #[test]
    fn groups_tables_by_database_sorted_by_name() {
        let tree = build_tree(vec![
            row("shop", Some(("orders", "BASE TABLE"))),
            row("app", Some(("users", "BASE TABLE"))),
            row("app", Some(("active_users", "VIEW"))),
        ]);

        assert_eq!(
            tree,
            SchemaTree {
                schemas: vec![
                    SchemaNode {
                        name: "app".into(),
                        tables: vec![
                            table("active_users", TableKind::View),
                            table("users", TableKind::Table),
                        ],
                    },
                    SchemaNode {
                        name: "shop".into(),
                        tables: vec![table("orders", TableKind::Table)],
                    },
                ],
            }
        );
    }

    #[test]
    fn keeps_databases_without_tables() {
        let tree = build_tree(vec![row("empty", None)]);

        assert_eq!(
            tree.schemas,
            [SchemaNode {
                name: "empty".into(),
                tables: vec![],
            }]
        );
    }

    #[test]
    fn skips_table_types_the_sidebar_does_not_show() {
        assert_eq!(table_kind("SYSTEM VIEW"), None);
        let tree = build_tree(vec![row("app", Some(("x", "SYSTEM VIEW")))]);

        assert!(tree.schemas[0].tables.is_empty());
    }

    #[test]
    fn reports_a_missing_table_as_no_such_table() {
        assert_eq!(
            no_such_table("app", "nope"),
            DriverError::Query {
                message: "app.nope does not exist".into(),
                code: Some("42S02".into()),
            }
        );
    }
}
