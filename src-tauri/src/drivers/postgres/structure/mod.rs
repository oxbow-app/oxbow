//! `table_structure` for PostgreSQL: one relation query to find the oid, then the columns, constraints,
//! incoming foreign keys, indexes and triggers in parallel (tokio-postgres pipelines them on the one
//! connection), assembled into the domain type with the DDL rebuilt from the same rows.

mod ddl;
mod diagram;
mod rows;
mod sql;

use async_trait::async_trait;
use tokio_postgres::Row;
use tokio_postgres::types::ToSql;

use crate::domain::{
    CheckConstraint, DriverError, ForeignKey, PrimaryKey, SchemaDiagram, StructureColumn,
    TableIndex, TableStructure, TableTrigger, UniqueConstraint,
};
use crate::drivers::TableStructureReader;

use super::errors::{self, Phase};
use super::introspection::undefined_table;
use super::session::PostgresSession;
use ddl::{DdlParts, build_ddl};
use rows::{ColumnRow, ConstraintRow, IncomingKeyRow, IndexRow, RelationRow, TriggerRow};

#[async_trait]
impl TableStructureReader for PostgresSession {
    async fn table_structure(
        &self,
        schema: &str,
        table: &str,
    ) -> Result<TableStructure, DriverError> {
        let to_driver_error =
            |error: tokio_postgres::Error| errors::map_error(&error, Phase::Session);
        let relation = self
            .client
            .query_opt(sql::RELATION_SQL, &[&schema, &table])
            .await
            .map_err(to_driver_error)?
            .ok_or_else(|| undefined_table(schema, table))?;
        let relation = relation_row(&relation).map_err(to_driver_error)?;

        let oid = relation.oid;
        let by_oid: [&(dyn ToSql + Sync); 1] = [&oid];
        let (columns, constraints, incoming, indexes, triggers) = futures_util::try_join!(
            self.client.query(sql::COLUMNS_SQL, &by_oid),
            self.client.query(sql::CONSTRAINTS_SQL, &by_oid),
            self.client.query(sql::REFERENCED_BY_SQL, &by_oid),
            self.client.query(sql::INDEXES_SQL, &by_oid),
            self.client.query(sql::TRIGGERS_SQL, &by_oid),
        )
        .map_err(to_driver_error)?;

        let catalog = Catalog {
            relation,
            columns: decode(&columns, column_row).map_err(to_driver_error)?,
            constraints: decode(&constraints, constraint_row).map_err(to_driver_error)?,
            incoming: decode(&incoming, incoming_key_row).map_err(to_driver_error)?,
            indexes: decode(&indexes, index_row).map_err(to_driver_error)?,
            triggers: decode(&triggers, trigger_row).map_err(to_driver_error)?,
        };
        Ok(assemble(schema, table, catalog))
    }

    async fn schema_diagram(&self, schema: &str) -> Result<SchemaDiagram, DriverError> {
        diagram::read(self, schema).await
    }
}

/// Everything read from the catalog for one relation.
struct Catalog {
    relation: RelationRow,
    columns: Vec<ColumnRow>,
    constraints: Vec<ConstraintRow>,
    incoming: Vec<IncomingKeyRow>,
    indexes: Vec<IndexRow>,
    triggers: Vec<TriggerRow>,
}

fn decode<T>(
    rows: &[Row],
    read: fn(&Row) -> Result<T, tokio_postgres::Error>,
) -> Result<Vec<T>, tokio_postgres::Error> {
    rows.iter().map(read).collect()
}

fn relation_row(row: &Row) -> Result<RelationRow, tokio_postgres::Error> {
    Ok(RelationRow {
        oid: row.try_get(0)?,
        relkind: row.try_get(1)?,
        comment: row.try_get(2)?,
        qualified_name: row.try_get(3)?,
        persistence: row.try_get(4)?,
        partition_key: row.try_get(5)?,
        view_definition: row.try_get(6)?,
    })
}

fn column_row(row: &Row) -> Result<ColumnRow, tokio_postgres::Error> {
    Ok(ColumnRow {
        name: row.try_get(0)?,
        quoted_name: row.try_get(1)?,
        data_type: row.try_get(2)?,
        nullable: row.try_get(3)?,
        identity: row.try_get(4)?,
        generated: row.try_get(5)?,
        expression: row.try_get(6)?,
        comment: row.try_get(7)?,
        collation: row.try_get(8)?,
    })
}

fn constraint_row(row: &Row) -> Result<ConstraintRow, tokio_postgres::Error> {
    Ok(ConstraintRow {
        name: row.try_get(0)?,
        quoted_name: row.try_get(1)?,
        kind: row.try_get(2)?,
        definition: row.try_get(3)?,
        expression: row.try_get(4)?,
        columns: row.try_get(5)?,
        referenced_schema: row.try_get(6)?,
        referenced_table: row.try_get(7)?,
        referenced_columns: row.try_get(8)?,
        on_update: row.try_get(9)?,
        on_delete: row.try_get(10)?,
    })
}

fn incoming_key_row(row: &Row) -> Result<IncomingKeyRow, tokio_postgres::Error> {
    Ok(IncomingKeyRow {
        name: row.try_get(0)?,
        schema: row.try_get(1)?,
        table: row.try_get(2)?,
        columns: row.try_get(3)?,
        referenced_columns: row.try_get(4)?,
        on_update: row.try_get(5)?,
        on_delete: row.try_get(6)?,
    })
}

fn index_row(row: &Row) -> Result<IndexRow, tokio_postgres::Error> {
    Ok(IndexRow {
        name: row.try_get(0)?,
        method: row.try_get(1)?,
        unique: row.try_get(2)?,
        primary: row.try_get(3)?,
        columns: row.try_get(4)?,
        predicate: row.try_get(5)?,
        definition: row.try_get(6)?,
        backs_constraint: row.try_get(7)?,
    })
}

fn trigger_row(row: &Row) -> Result<TriggerRow, tokio_postgres::Error> {
    Ok(TriggerRow {
        name: row.try_get(0)?,
        tgtype: row.try_get(1)?,
        definition: row.try_get(2)?,
    })
}

/// Turns the catalog rows into the domain type. Lists are sorted by name in byte order, so the result does
/// not depend on the server's collation.
fn assemble(schema: &str, table: &str, catalog: Catalog) -> TableStructure {
    let ddl = build_ddl(&DdlParts {
        relation: &catalog.relation,
        columns: &catalog.columns,
        constraints: &catalog.constraints,
        indexes: &catalog.indexes,
        triggers: &catalog.triggers,
    });
    let primary_key = primary_key_of(&catalog.constraints);
    let columns = structure_columns(&catalog.columns, primary_key.as_ref());

    let mut foreign_keys: Vec<ForeignKey> = catalog
        .constraints
        .iter()
        .filter(|constraint| constraint.kind == "f")
        .map(|constraint| foreign_key(schema, table, constraint))
        .collect();
    foreign_keys.sort_by(|left, right| left.name.cmp(&right.name));

    let mut referenced_by: Vec<ForeignKey> = catalog
        .incoming
        .into_iter()
        .map(|key| ForeignKey {
            name: key.name,
            schema: key.schema,
            table: key.table,
            columns: key.columns,
            referenced_schema: schema.to_owned(),
            referenced_table: table.to_owned(),
            referenced_columns: key.referenced_columns,
            on_update: rows::referential_action(&key.on_update),
            on_delete: rows::referential_action(&key.on_delete),
        })
        .collect();
    referenced_by.sort_by(|left, right| {
        (&left.schema, &left.table, &left.name).cmp(&(&right.schema, &right.table, &right.name))
    });

    let mut checks: Vec<CheckConstraint> = catalog
        .constraints
        .iter()
        .filter(|constraint| constraint.kind == "c")
        .map(|constraint| CheckConstraint {
            name: constraint.name.clone(),
            expression: constraint.expression.clone().unwrap_or_default(),
        })
        .collect();
    checks.sort_by(|left, right| left.name.cmp(&right.name));

    let mut uniques: Vec<UniqueConstraint> = catalog
        .constraints
        .iter()
        .filter(|constraint| constraint.kind == "u")
        .map(|constraint| UniqueConstraint {
            name: constraint.name.clone(),
            columns: constraint.columns.clone(),
        })
        .collect();
    uniques.sort_by(|left, right| left.name.cmp(&right.name));

    let indexes = table_indexes(catalog.indexes);

    let mut triggers: Vec<TableTrigger> = catalog
        .triggers
        .into_iter()
        .map(|trigger| TableTrigger {
            name: trigger.name,
            timing: rows::trigger_timing(trigger.tgtype),
            events: rows::trigger_events(trigger.tgtype),
            for_each_row: rows::trigger_for_each_row(trigger.tgtype),
            definition: trigger.definition,
        })
        .collect();
    triggers.sort_by(|left, right| left.name.cmp(&right.name));

    let relation = catalog.relation;
    TableStructure {
        schema: schema.to_owned(),
        name: table.to_owned(),
        kind: rows::relation_kind(&relation.relkind),
        comment: relation.comment,
        columns,
        primary_key,
        indexes,
        foreign_keys,
        referenced_by,
        checks,
        uniques,
        triggers,
        view_definition: relation.view_definition,
        ddl,
    }
}

/// The primary key among a relation's constraints.
fn primary_key_of(constraints: &[ConstraintRow]) -> Option<PrimaryKey> {
    constraints
        .iter()
        .find(|constraint| constraint.kind == "p")
        .map(|constraint| PrimaryKey {
            name: constraint.name.clone(),
            columns: constraint.columns.clone(),
        })
}

fn structure_columns(
    columns: &[ColumnRow],
    primary_key: Option<&PrimaryKey>,
) -> Vec<StructureColumn> {
    let key_columns = primary_key
        .map(|key| key.columns.as_slice())
        .unwrap_or_default();
    columns
        .iter()
        .map(|column| StructureColumn {
            name: column.name.clone(),
            data_type: column.data_type.clone(),
            nullable: column.nullable,
            default: column
                .expression
                .clone()
                .filter(|_| column.generated.is_empty()),
            comment: column.comment.clone(),
            identity: rows::identity(&column.identity),
            generated: rows::generated(&column.generated, column.expression.as_deref()),
            on_update: None,
            collation: column.collation.as_deref().map(rows::unquote_identifier),
            is_primary_key: key_columns.contains(&column.name),
        })
        .collect()
}

/// A foreign key declared on `schema.table`.
fn foreign_key(schema: &str, table: &str, constraint: &ConstraintRow) -> ForeignKey {
    ForeignKey {
        name: constraint.name.clone(),
        schema: schema.to_owned(),
        table: table.to_owned(),
        columns: constraint.columns.clone(),
        referenced_schema: constraint.referenced_schema.clone().unwrap_or_default(),
        referenced_table: constraint.referenced_table.clone().unwrap_or_default(),
        referenced_columns: constraint.referenced_columns.clone(),
        on_update: rows::referential_action(&constraint.on_update),
        on_delete: rows::referential_action(&constraint.on_delete),
    }
}

/// Sorted by name.
fn table_indexes(indexes: Vec<IndexRow>) -> Vec<TableIndex> {
    let mut indexes: Vec<TableIndex> = indexes
        .into_iter()
        .map(|index| TableIndex {
            name: index.name,
            columns: index.columns,
            unique: index.unique,
            primary: index.primary,
            method: index.method,
            predicate: index.predicate,
        })
        .collect();
    indexes.sort_by(|left, right| left.name.cmp(&right.name));
    indexes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ReferentialAction, TableKind};

    fn catalog() -> Catalog {
        Catalog {
            relation: RelationRow {
                oid: 7,
                relkind: "r".into(),
                comment: Some("Orders".into()),
                qualified_name: "app.orders".into(),
                persistence: "p".into(),
                partition_key: None,
                view_definition: None,
            },
            columns: vec![
                ColumnRow {
                    name: "id".into(),
                    quoted_name: "id".into(),
                    data_type: "bigint".into(),
                    nullable: false,
                    identity: "d".into(),
                    generated: String::new(),
                    expression: None,
                    comment: None,
                    collation: None,
                },
                ColumnRow {
                    name: "total".into(),
                    quoted_name: "total".into(),
                    data_type: "numeric".into(),
                    nullable: true,
                    identity: String::new(),
                    generated: "s".into(),
                    expression: Some("price * 2".into()),
                    comment: None,
                    collation: None,
                },
            ],
            constraints: vec![
                ConstraintRow {
                    name: "orders_pkey".into(),
                    quoted_name: "orders_pkey".into(),
                    kind: "p".into(),
                    definition: "PRIMARY KEY (id)".into(),
                    expression: None,
                    columns: vec!["id".into()],
                    referenced_schema: None,
                    referenced_table: None,
                    referenced_columns: Vec::new(),
                    on_update: " ".into(),
                    on_delete: " ".into(),
                },
                ConstraintRow {
                    name: "orders_user_fkey".into(),
                    quoted_name: "orders_user_fkey".into(),
                    kind: "f".into(),
                    definition: "FOREIGN KEY (id) REFERENCES app.users(id) ON DELETE CASCADE"
                        .into(),
                    expression: None,
                    columns: vec!["id".into()],
                    referenced_schema: Some("app".into()),
                    referenced_table: Some("users".into()),
                    referenced_columns: vec!["id".into()],
                    on_update: "a".into(),
                    on_delete: "c".into(),
                },
            ],
            incoming: vec![IncomingKeyRow {
                name: "lines_order_fkey".into(),
                schema: "app".into(),
                table: "lines".into(),
                columns: vec!["order_id".into()],
                referenced_columns: vec!["id".into()],
                on_update: "a".into(),
                on_delete: "n".into(),
            }],
            indexes: Vec::new(),
            triggers: Vec::new(),
        }
    }

    #[test]
    fn the_primary_key_marks_its_columns() {
        let structure = assemble("app", "orders", catalog());

        assert_eq!(
            structure.primary_key,
            Some(PrimaryKey {
                name: "orders_pkey".into(),
                columns: vec!["id".into()],
            })
        );
        assert!(structure.columns[0].is_primary_key);
        assert!(!structure.columns[1].is_primary_key);
    }

    #[test]
    fn a_generated_column_has_no_default() {
        let structure = assemble("app", "orders", catalog());

        assert_eq!(structure.columns[1].default, None);
        assert_eq!(
            structure.columns[1]
                .generated
                .as_ref()
                .map(|g| g.expression.as_str()),
            Some("price * 2")
        );
    }

    #[test]
    fn foreign_keys_are_seen_from_both_ends() {
        let structure = assemble("app", "orders", catalog());

        let outgoing = &structure.foreign_keys[0];
        assert_eq!(
            (outgoing.table.as_str(), outgoing.referenced_table.as_str()),
            ("orders", "users")
        );
        assert_eq!(outgoing.on_delete, ReferentialAction::Cascade);
        let incoming = &structure.referenced_by[0];
        assert_eq!(
            (incoming.table.as_str(), incoming.referenced_table.as_str()),
            ("lines", "orders")
        );
        assert_eq!(incoming.on_delete, ReferentialAction::SetNull);
    }

    #[test]
    fn a_table_has_no_view_definition() {
        let structure = assemble("app", "orders", catalog());

        assert_eq!(structure.kind, TableKind::Table);
        assert_eq!(structure.view_definition, None);
        assert!(structure.ddl.starts_with("CREATE TABLE app.orders ("));
    }
}
