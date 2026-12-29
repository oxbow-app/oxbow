//! The sidebar structure, read from `pg_catalog` (it shows every relation the role can see, unlike
//! `information_schema`, which hides relations the role has no privilege on and has no materialized views).

use std::collections::BTreeMap;

use async_trait::async_trait;

use crate::domain::{ColumnMeta, DriverError, SchemaNode, SchemaTree, TableKind, TableNode};
use crate::drivers::SchemaIntrospector;

use super::errors::{self, Phase};
use super::session::PostgresSession;

/// System schemas hidden from the sidebar; `pg_toast*` and `pg_temp_*` are excluded by prefix in the query.
const HIDDEN_SCHEMAS: [&str; 2] = ["pg_catalog", "information_schema"];

/// Every visible schema, with its tables (`r`), partitioned tables (`p`), foreign tables (`f`), views (`v`)
/// and materialized views (`m`). Partitions are left out: they are reached through their parent. Schemas
/// without relations still get a row (with NULL relation columns) so they show up empty.
const SCHEMA_SQL: &str = r"
SELECT n.nspname::text, c.relname::text, c.relkind::text
FROM pg_catalog.pg_namespace n
LEFT JOIN pg_catalog.pg_class c
  ON c.relnamespace = n.oid
 AND c.relkind IN ('r', 'p', 'f', 'v', 'm')
 AND NOT c.relispartition
WHERE n.nspname::text <> ALL($1::text[])
  AND n.nspname NOT LIKE 'pg\_toast%'
  AND n.nspname NOT LIKE 'pg\_temp\_%'
";

/// The columns of one relation in definition order, with nullability and primary key membership.
const COLUMNS_SQL: &str = r"
SELECT a.attname::text, t.typname::text, NOT a.attnotnull, COALESCE(a.attnum = ANY(i.indkey), false)
FROM pg_catalog.pg_attribute a
JOIN pg_catalog.pg_class c ON c.oid = a.attrelid
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
JOIN pg_catalog.pg_type t ON t.oid = a.atttypid
LEFT JOIN pg_catalog.pg_index i ON i.indrelid = c.oid AND i.indisprimary
WHERE n.nspname = $1 AND c.relname = $2 AND a.attnum > 0 AND NOT a.attisdropped
ORDER BY a.attnum
";

/// Tells a relation without columns (`CREATE TABLE t ()`) apart from one that does not exist.
const RELATION_EXISTS_SQL: &str = r"
SELECT EXISTS (
  SELECT 1
  FROM pg_catalog.pg_class c
  JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
  WHERE n.nspname = $1 AND c.relname = $2
)
";

const SQLSTATE_UNDEFINED_TABLE: &str = "42P01";

/// One row of `SCHEMA_SQL`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RelationRow {
    schema: String,
    relation: Option<String>,
    relkind: Option<String>,
}

#[async_trait]
impl SchemaIntrospector for PostgresSession {
    async fn schema(&self) -> Result<SchemaTree, DriverError> {
        let to_driver_error =
            |error: tokio_postgres::Error| errors::map_error(&error, Phase::Session);
        let rows = self
            .client
            .query(SCHEMA_SQL, &[&HIDDEN_SCHEMAS.as_slice()])
            .await
            .map_err(to_driver_error)?;
        let relations = rows
            .iter()
            .map(|row| {
                Ok(RelationRow {
                    schema: row.try_get(0)?,
                    relation: row.try_get(1)?,
                    relkind: row.try_get(2)?,
                })
            })
            .collect::<Result<Vec<_>, tokio_postgres::Error>>()
            .map_err(to_driver_error)?;
        Ok(build_tree(relations))
    }

    async fn columns(&self, schema: &str, table: &str) -> Result<Vec<ColumnMeta>, DriverError> {
        let to_driver_error =
            |error: tokio_postgres::Error| errors::map_error(&error, Phase::Session);
        let rows = self
            .client
            .query(COLUMNS_SQL, &[&schema, &table])
            .await
            .map_err(to_driver_error)?;
        let columns = rows
            .iter()
            .map(|row| {
                Ok(ColumnMeta {
                    name: row.try_get(0)?,
                    type_name: row.try_get(1)?,
                    nullable: Some(row.try_get(2)?),
                    is_primary_key: row.try_get(3)?,
                    source: None,
                })
            })
            .collect::<Result<Vec<_>, tokio_postgres::Error>>()
            .map_err(to_driver_error)?;
        if !columns.is_empty() {
            return Ok(columns);
        }

        let exists: bool = self
            .client
            .query_one(RELATION_EXISTS_SQL, &[&schema, &table])
            .await
            .and_then(|row| row.try_get(0))
            .map_err(to_driver_error)?;
        if !exists {
            return Err(undefined_table(schema, table));
        }
        Ok(columns)
    }
}

pub(super) fn undefined_table(schema: &str, table: &str) -> DriverError {
    DriverError::Query {
        message: format!("{schema}.{table} does not exist"),
        code: Some(SQLSTATE_UNDEFINED_TABLE.to_owned()),
    }
}

/// Groups relation rows by schema. Schemas and their relations are sorted by name (byte order, so the result
/// does not depend on the server's collation).
fn build_tree(rows: Vec<RelationRow>) -> SchemaTree {
    let mut schemas: BTreeMap<String, Vec<TableNode>> = BTreeMap::new();
    for row in rows {
        let tables = schemas.entry(row.schema).or_default();
        let (Some(name), Some(relkind)) = (row.relation, row.relkind) else {
            continue;
        };
        let Some(kind) = table_kind(&relkind) else {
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

fn table_kind(relkind: &str) -> Option<TableKind> {
    match relkind {
        "r" | "p" | "f" => Some(TableKind::Table),
        "v" => Some(TableKind::View),
        "m" => Some(TableKind::MaterializedView),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{RelationRow, build_tree, table_kind, undefined_table};
    use crate::domain::{DriverError, SchemaNode, SchemaTree, TableKind, TableNode};

    fn row(schema: &str, relation: Option<(&str, &str)>) -> RelationRow {
        RelationRow {
            schema: schema.to_owned(),
            relation: relation.map(|(name, _)| name.to_owned()),
            relkind: relation.map(|(_, kind)| kind.to_owned()),
        }
    }

    fn table(name: &str, kind: TableKind) -> TableNode {
        TableNode {
            name: name.to_owned(),
            kind,
        }
    }

    #[test]
    fn groups_relations_by_schema_sorted_by_name() {
        let tree = build_tree(vec![
            row("sales", Some(("orders", "r"))),
            row("public", Some(("users", "r"))),
            row("public", Some(("active_users", "v"))),
            row("sales", Some(("daily_totals", "m"))),
        ]);

        assert_eq!(
            tree,
            SchemaTree {
                schemas: vec![
                    SchemaNode {
                        name: "public".into(),
                        tables: vec![
                            table("active_users", TableKind::View),
                            table("users", TableKind::Table),
                        ],
                    },
                    SchemaNode {
                        name: "sales".into(),
                        tables: vec![
                            table("daily_totals", TableKind::MaterializedView),
                            table("orders", TableKind::Table),
                        ],
                    },
                ],
            }
        );
    }

    #[test]
    fn keeps_schemas_without_relations() {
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
    fn maps_partitioned_and_foreign_tables_to_tables() {
        assert_eq!(table_kind("p"), Some(TableKind::Table));
        assert_eq!(table_kind("f"), Some(TableKind::Table));
    }

    #[test]
    fn skips_relation_kinds_the_sidebar_does_not_show() {
        let tree = build_tree(vec![row("public", Some(("users_seq", "S")))]);

        assert!(tree.schemas[0].tables.is_empty());
    }

    #[test]
    fn reports_a_missing_table_as_undefined_table() {
        assert_eq!(
            undefined_table("public", "nope"),
            DriverError::Query {
                message: "public.nope does not exist".into(),
                code: Some("42P01".into()),
            }
        );
    }
}
