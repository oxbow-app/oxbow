//! Which table column each result column reads, for sinks that ask (`BatchSink::wants_sources`). PostgreSQL
//! sends a table OID and a column number with every result field (0 for a computed value); one catalog read
//! turns them into names, and says which ones are in their table's primary key. A column read through a
//! view gets the view, as PostgreSQL reports it (and a view has no primary key).

use std::collections::HashMap;

use tokio_postgres::{Client, Column};

use crate::domain::ColumnSource;

/// A result column's table column, and whether it is in that table's primary key.
pub(super) type Sourced = (ColumnSource, bool);

/// The names of the table columns behind `columns`, one per column, `None` where PostgreSQL gave no table.
pub(super) async fn column_sources(
    client: &Client,
    columns: &[Column],
) -> Result<Vec<Option<Sourced>>, tokio_postgres::Error> {
    let fields: Vec<Field> = columns
        .iter()
        .map(|column| Field {
            table: column.table_oid().filter(|oid| *oid != 0),
            number: column.column_id().filter(|number| *number > 0),
        })
        .collect();
    let mut tables: Vec<u32> = fields.iter().filter_map(|field| field.table).collect();
    tables.sort_unstable();
    tables.dedup();
    if tables.is_empty() {
        return Ok(vec![None; columns.len()]);
    }
    let rows = client
        .query(
            "SELECT a.attrelid, a.attnum, n.nspname, c.relname, a.attname, \
             EXISTS (SELECT 1 FROM pg_catalog.pg_index i \
                     WHERE i.indrelid = a.attrelid AND i.indisprimary AND a.attnum = ANY(i.indkey)) \
             FROM pg_catalog.pg_attribute a \
             JOIN pg_catalog.pg_class c ON c.oid = a.attrelid \
             JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
             WHERE a.attrelid = ANY($1) AND a.attnum > 0 AND NOT a.attisdropped",
            &[&tables],
        )
        .await?;
    let mut catalog = HashMap::with_capacity(rows.len());
    for row in rows {
        catalog.insert(
            (row.try_get::<_, u32>(0)?, row.try_get::<_, i16>(1)?),
            (
                ColumnSource {
                    schema: row.try_get(2)?,
                    table: row.try_get(3)?,
                    column: row.try_get(4)?,
                },
                row.try_get(5)?,
            ),
        );
    }
    Ok(match_sources(&fields, &catalog))
}

/// What PostgreSQL says about one result field.
#[derive(Debug, Clone, Copy)]
struct Field {
    table: Option<u32>,
    number: Option<i16>,
}

fn match_sources(fields: &[Field], catalog: &HashMap<(u32, i16), Sourced>) -> Vec<Option<Sourced>> {
    fields
        .iter()
        .map(|field| {
            let key = (field.table?, field.number?);
            catalog.get(&key).cloned()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(column: &str) -> Sourced {
        (
            ColumnSource {
                schema: "public".into(),
                table: "people".into(),
                column: column.into(),
            },
            column == "id",
        )
    }

    #[test]
    fn fields_with_a_table_and_a_number_get_their_names_and_the_rest_get_none() {
        let catalog = HashMap::from([((10, 1), source("id")), ((10, 2), source("secret"))]);
        let fields = [
            Field {
                table: Some(10),
                number: Some(2),
            },
            // A computed value: no table.
            Field {
                table: None,
                number: None,
            },
            // A whole-row reference: the table, but no column.
            Field {
                table: Some(10),
                number: None,
            },
            // A table the catalog read did not return (dropped meanwhile).
            Field {
                table: Some(11),
                number: Some(1),
            },
        ];
        assert_eq!(
            match_sources(&fields, &catalog),
            [Some(source("secret")), None, None, None]
        );
    }
}
