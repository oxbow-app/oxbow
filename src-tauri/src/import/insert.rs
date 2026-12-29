use crate::dialects::engine_dialect;
use crate::domain::{Cell, EngineKind};
use crate::edits::{Statement, TableRef};

/// The most rows one `INSERT` carries.
pub const MAX_ROWS_PER_INSERT: usize = 500;
/// The most parameters one statement binds: PostgreSQL and MySQL both stop at 65,535.
const MAX_PARAMETERS: usize = 65_535;

/// How many rows of `column_count` columns fit one `INSERT`.
pub fn rows_per_insert(column_count: usize) -> usize {
    (MAX_PARAMETERS / column_count.max(1)).clamp(1, MAX_ROWS_PER_INSERT)
}

/// One multi-row `INSERT` of `rows` (one cell per column of `columns`) into `table`, with every value a
/// parameter. The caller keeps `rows` within [`rows_per_insert`].
pub fn insert_rows(
    engine: EngineKind,
    table: &TableRef,
    columns: &[String],
    rows: &[Vec<Cell>],
) -> Statement {
    let dialect = engine_dialect(engine).statements;
    let table_sql = match &table.schema {
        Some(schema) => format!(
            "{}.{}",
            dialect.quote_identifier(schema),
            dialect.quote_identifier(&table.table)
        ),
        None => dialect.quote_identifier(&table.table),
    };
    let column_sql = columns
        .iter()
        .map(|column| dialect.quote_identifier(column))
        .collect::<Vec<_>>()
        .join(", ");

    let mut params = Vec::with_capacity(rows.len() * columns.len());
    let values = rows
        .iter()
        .map(|row| {
            let tuple = row
                .iter()
                .map(|cell| {
                    let (sql, param) = dialect.bind(cell, dialect.placeholder(params.len() + 1));
                    params.push(param);
                    sql
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("({tuple})")
        })
        .collect::<Vec<_>>()
        .join(", ");
    Statement {
        sql: format!("INSERT INTO {table_sql} ({column_sql}) VALUES {values}"),
        params,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> TableRef {
        TableRef {
            schema: Some("public".into()),
            table: "people".into(),
        }
    }

    fn columns() -> Vec<String> {
        vec!["id".into(), "name".into()]
    }

    fn rows() -> Vec<Vec<Cell>> {
        vec![
            vec![Cell::Int(1), Cell::Text("Ada".into())],
            vec![Cell::Int(2), Cell::Null],
        ]
    }

    #[test]
    fn postgres_numbers_the_placeholders_across_rows() {
        let statement = insert_rows(EngineKind::Postgres, &table(), &columns(), &rows());

        assert_eq!(
            statement.sql,
            r#"INSERT INTO "public"."people" ("id", "name") VALUES ($1, $2), ($3, $4)"#
        );
        assert_eq!(
            statement.params,
            vec![
                Cell::Int(1),
                Cell::Text("Ada".into()),
                Cell::Int(2),
                Cell::Null
            ]
        );
    }

    #[test]
    fn mysql_quotes_with_backticks() {
        let statement = insert_rows(EngineKind::MySql, &table(), &columns(), &rows()[..1]);

        assert_eq!(
            statement.sql,
            "INSERT INTO `public`.`people` (`id`, `name`) VALUES (?, ?)"
        );
    }

    #[test]
    fn rows_per_insert_stays_under_the_parameter_limit() {
        assert_eq!(rows_per_insert(2), MAX_ROWS_PER_INSERT);
        assert_eq!(rows_per_insert(200), 327);
        assert_eq!(rows_per_insert(100_000), 1);
        assert_eq!(rows_per_insert(0), MAX_ROWS_PER_INSERT);
    }
}
