//! `table_structure` for MySQL: `information_schema` for the parts, `SHOW CREATE TABLE|VIEW` for the DDL.
//! The queries run one after another on the session's connection, under one lock.

mod diagram;
mod rows;
mod sql;

pub(super) use sql::quote_identifier;

use async_trait::async_trait;
use mysql_async::Row;
use mysql_async::prelude::Queryable;

use crate::domain::{
    CheckConstraint, DriverError, EngineKind, PrimaryKey, SchemaDiagram, StructureColumn,
    TableIndex, TableKind, TableStructure, UniqueConstraint,
};
use crate::drivers::TableStructureReader;

use super::introspection::{no_such_table, session_error, take};
use super::session::MySqlSession;
use rows::{ColumnRow, ForeignKeyPartRow, IndexPartRow, TriggerRow};

#[async_trait]
impl TableStructureReader for MySqlSession {
    async fn table_structure(
        &self,
        schema: &str,
        table: &str,
    ) -> Result<TableStructure, DriverError> {
        let mut conn = self.conn.lock().await;
        let key = (schema, table);

        let relation: Option<Row> = conn
            .exec_first(sql::RELATION_SQL, key)
            .await
            .map_err(session_error)?;
        let Some(mut relation) = relation else {
            return Err(no_such_table(schema, table));
        };
        let table_type: String = take(&mut relation, 0)?;
        let comment: String = take(&mut relation, 1)?;
        let kind = if table_type == "VIEW" {
            TableKind::View
        } else {
            TableKind::Table
        };

        let columns: Vec<Row> = conn
            .exec(sql::COLUMNS_SQL, key)
            .await
            .map_err(session_error)?;
        let indexes: Vec<Row> = conn
            .exec(sql::indexes_sql(self.engine()), key)
            .await
            .map_err(session_error)?;
        let checks: Vec<Row> = conn
            .exec(sql::CHECKS_SQL, key)
            .await
            .map_err(session_error)?;
        let foreign_keys: Vec<Row> = conn
            .exec(sql::FOREIGN_KEYS_SQL, key)
            .await
            .map_err(session_error)?;
        let referenced_by: Vec<Row> = conn
            .exec(sql::REFERENCED_BY_SQL, key)
            .await
            .map_err(session_error)?;
        let triggers: Vec<Row> = conn
            .exec(sql::TRIGGERS_SQL, key)
            .await
            .map_err(session_error)?;
        let view_definition = match kind {
            TableKind::View => {
                let row: Option<Row> = conn
                    .exec_first(sql::VIEW_SQL, key)
                    .await
                    .map_err(session_error)?;
                row.map(|mut row| take::<String>(&mut row, 0)).transpose()?
            }
            _ => None,
        };
        let create: Option<Row> = conn
            .query_first(sql::show_create_sql(kind == TableKind::View, schema, table))
            .await
            .map_err(session_error)?;
        let create: String = match create {
            Some(mut row) => take(&mut row, 1)?,
            None => return Err(no_such_table(schema, table)),
        };
        drop(conn);

        let columns = read_rows(columns, column_row)?;
        let indexes = rows::group_indexes(read_rows(indexes, index_part_row)?);
        let mut foreign_keys = rows::group_foreign_keys(read_rows(foreign_keys, fk_part_row)?);
        foreign_keys.sort_by(|left, right| left.name.cmp(&right.name));
        let referenced_by = rows::group_foreign_keys(read_rows(referenced_by, fk_part_row)?);
        let triggers = rows::triggers(table, read_rows(triggers, trigger_row)?);
        let checks = read_rows(checks, |row| {
            Ok(CheckConstraint {
                name: take(row, 0)?,
                expression: take(row, 1)?,
            })
        })?;

        let primary_key = primary_key_of(&indexes);
        let uniques = indexes
            .iter()
            .filter(|index| index.unique && !index.primary)
            .map(|index| UniqueConstraint {
                name: index.name.clone(),
                columns: index.columns.clone(),
            })
            .collect();
        let columns = structure_columns(self.engine(), columns, primary_key.as_ref());

        Ok(TableStructure {
            schema: schema.to_owned(),
            name: table.to_owned(),
            kind,
            // A view's TABLE_COMMENT is the word `VIEW`, not a comment.
            comment: (kind == TableKind::Table)
                .then(|| rows::non_empty(comment))
                .flatten(),
            columns,
            primary_key,
            indexes,
            foreign_keys,
            referenced_by,
            checks,
            uniques,
            ddl: rows::ddl_with_triggers(&create, &triggers),
            triggers,
            view_definition,
        })
    }

    async fn schema_diagram(&self, schema: &str) -> Result<SchemaDiagram, DriverError> {
        diagram::read(self, schema).await
    }
}

/// The index backing the primary key, as one.
fn primary_key_of(indexes: &[TableIndex]) -> Option<PrimaryKey> {
    indexes
        .iter()
        .find(|index| index.primary)
        .map(|index| PrimaryKey {
            name: index.name.clone(),
            columns: index.columns.clone(),
        })
}

fn structure_columns(
    engine: EngineKind,
    columns: Vec<ColumnRow>,
    primary_key: Option<&PrimaryKey>,
) -> Vec<StructureColumn> {
    let key_columns = primary_key
        .map(|key| key.columns.as_slice())
        .unwrap_or_default();
    columns
        .into_iter()
        .map(|column| StructureColumn {
            is_primary_key: key_columns.contains(&column.name),
            default: match engine {
                EngineKind::MariaDb => rows::mariadb_column_default(column.default.as_deref()),
                _ => rows::column_default(
                    column.default.as_deref(),
                    &column.data_type,
                    &column.extra,
                ),
            },
            identity: rows::identity(&column.extra),
            generated: rows::generated(&column.extra, &column.generation_expression),
            on_update: rows::on_update(&column.extra),
            comment: rows::non_empty(column.comment),
            collation: column.collation,
            nullable: column.nullable,
            data_type: column.column_type,
            name: column.name,
        })
        .collect()
}

fn read_rows<T>(
    rows: Vec<Row>,
    read: impl Fn(&mut Row) -> Result<T, DriverError>,
) -> Result<Vec<T>, DriverError> {
    rows.into_iter().map(|mut row| read(&mut row)).collect()
}

fn column_row(row: &mut Row) -> Result<ColumnRow, DriverError> {
    Ok(ColumnRow {
        name: take(row, 0)?,
        column_type: take(row, 1)?,
        nullable: take::<i64>(row, 2)? != 0,
        default: take(row, 3)?,
        extra: take(row, 4)?,
        generation_expression: take(row, 5)?,
        comment: take(row, 6)?,
        data_type: take(row, 7)?,
        collation: take(row, 8)?,
    })
}

fn index_part_row(row: &mut Row) -> Result<IndexPartRow, DriverError> {
    Ok(IndexPartRow {
        index: take(row, 0)?,
        column: take(row, 1)?,
        expression: take(row, 2)?,
        non_unique: take::<i64>(row, 3)? != 0,
        index_type: take(row, 4)?,
        collation: take(row, 5)?,
        sub_part: take(row, 6)?,
    })
}

fn fk_part_row(row: &mut Row) -> Result<ForeignKeyPartRow, DriverError> {
    Ok(ForeignKeyPartRow {
        name: take(row, 0)?,
        schema: take(row, 1)?,
        table: take(row, 2)?,
        column: take(row, 3)?,
        referenced_schema: take(row, 4)?,
        referenced_table: take(row, 5)?,
        referenced_column: take(row, 6)?,
        update_rule: take(row, 7)?,
        delete_rule: take(row, 8)?,
    })
}

fn trigger_row(row: &mut Row) -> Result<TriggerRow, DriverError> {
    Ok(TriggerRow {
        name: take(row, 0)?,
        timing: take(row, 1)?,
        event: take(row, 2)?,
        orientation: take(row, 3)?,
        statement: take(row, 4)?,
    })
}
