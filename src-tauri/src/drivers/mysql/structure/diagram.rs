//! `schema_diagram` for MySQL: the tables of a database, then their columns, indexes and foreign keys, each in
//! one `information_schema` query for the whole database. The queries return the same columns as the
//! per-table ones in `sql.rs`, plus the table name last, so the same row readers decode them.

use std::collections::HashMap;

use mysql_async::Row;
use mysql_async::prelude::Queryable;

use crate::domain::{DiagramTable, DriverError, ForeignKey, SchemaDiagram, TableKind};

use super::super::introspection::{session_error, take};
use super::super::session::MySqlSession;
use super::{
    column_row, fk_part_row, index_part_row, primary_key_of, read_rows, structure_columns,
};
use super::{rows, sql};

const RELATIONS_SQL: &str = r"
SELECT TABLE_NAME, TABLE_TYPE, TABLE_COMMENT
FROM information_schema.TABLES
WHERE TABLE_SCHEMA = ?
";

/// `sql::COLUMNS_SQL` for every table of the database, with the table name last.
const COLUMNS_SQL: &str = r"
SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE = 'YES', COLUMN_DEFAULT, EXTRA, COALESCE(GENERATION_EXPRESSION, ''),
       COLUMN_COMMENT, DATA_TYPE, COLLATION_NAME, TABLE_NAME
FROM information_schema.COLUMNS
WHERE TABLE_SCHEMA = ?
ORDER BY TABLE_NAME, ORDINAL_POSITION
";

/// `sql::INDEXES_SQL` for every table of the database, with the table name last.
const INDEXES_SQL: &str = r"
SELECT INDEX_NAME, COLUMN_NAME, {expression}, NON_UNIQUE, INDEX_TYPE, COLLATION, SUB_PART, TABLE_NAME
FROM information_schema.STATISTICS
WHERE TABLE_SCHEMA = ?
ORDER BY TABLE_NAME, INDEX_NAME, SEQ_IN_INDEX
";

/// `sql::FOREIGN_KEYS_SQL` for every table of the database (its rows already name their table).
const FOREIGN_KEYS_SQL: &str = super::sql::foreign_keys_of_schema_sql();

/// Column of the table name in `COLUMNS_SQL` and `INDEXES_SQL`.
const COLUMNS_TABLE: usize = 9;
const INDEXES_TABLE: usize = 7;

pub(super) async fn read(
    session: &MySqlSession,
    schema: &str,
) -> Result<SchemaDiagram, DriverError> {
    let mut conn = session.conn.lock().await;
    let relations: Vec<Row> = conn
        .exec(RELATIONS_SQL, (schema,))
        .await
        .map_err(session_error)?;
    let columns: Vec<Row> = conn
        .exec(COLUMNS_SQL, (schema,))
        .await
        .map_err(session_error)?;
    let indexes: Vec<Row> = conn
        .exec(
            INDEXES_SQL.replace("{expression}", sql::expression_column(session.engine())),
            (schema,),
        )
        .await
        .map_err(session_error)?;
    let foreign_keys: Vec<Row> = conn
        .exec(FOREIGN_KEYS_SQL, (schema,))
        .await
        .map_err(session_error)?;
    drop(conn);

    let relations = read_rows(relations, |row| {
        Ok((
            take::<String>(row, 0)?,
            take::<String>(row, 1)?,
            take::<String>(row, 2)?,
        ))
    })?;
    let mut columns = by_table(columns, column_row, COLUMNS_TABLE)?;
    let mut indexes = by_table(indexes, index_part_row, INDEXES_TABLE)?;
    let mut foreign_keys: Vec<ForeignKey> =
        rows::group_foreign_keys(read_rows(foreign_keys, fk_part_row)?);
    foreign_keys.sort_by(|left, right| (&left.table, &left.name).cmp(&(&right.table, &right.name)));

    let mut tables: Vec<DiagramTable> = relations
        .into_iter()
        .map(|(name, table_type, comment)| {
            let kind = if table_type == "VIEW" {
                TableKind::View
            } else {
                TableKind::Table
            };
            let indexes = rows::group_indexes(indexes.remove(&name).unwrap_or_default());
            let primary_key = primary_key_of(&indexes);
            DiagramTable {
                columns: structure_columns(
                    session.engine(),
                    columns.remove(&name).unwrap_or_default(),
                    primary_key.as_ref(),
                ),
                primary_key,
                indexes,
                // A view's TABLE_COMMENT is the word `VIEW`, not a comment.
                comment: (kind == TableKind::Table)
                    .then(|| rows::non_empty(comment))
                    .flatten(),
                kind,
                name,
            }
        })
        .collect();
    tables.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(SchemaDiagram {
        schema: schema.to_owned(),
        tables,
        foreign_keys,
    })
}

/// Rows grouped by the table named in column `table`, in query order.
fn by_table<T>(
    rows: Vec<Row>,
    read: fn(&mut Row) -> Result<T, DriverError>,
    table: usize,
) -> Result<HashMap<String, Vec<T>>, DriverError> {
    let mut grouped: HashMap<String, Vec<T>> = HashMap::new();
    for mut row in rows {
        let name: String = take(&mut row, table)?;
        grouped.entry(name).or_default().push(read(&mut row)?);
    }
    Ok(grouped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_schema_queries_filter_by_database_only() {
        for sql in [RELATIONS_SQL, COLUMNS_SQL, INDEXES_SQL, FOREIGN_KEYS_SQL] {
            assert_eq!(sql.matches('?').count(), 1, "{sql}");
        }
    }
}
