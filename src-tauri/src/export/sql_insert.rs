use crate::dialects::engine_dialect;
use crate::domain::{Cell, ColumnMeta, EngineKind};
use crate::edits::{Dialect, TableRef};

use super::value::{array_text, float_text, is_plain_number};
use super::{ExportError, ExportOptions, ExportOutput, Exporter};

/// Rows per `INSERT` statement.
pub const ROWS_PER_INSERT: usize = 100;

/// Multi-row `INSERT` statements of [`ROWS_PER_INSERT`] rows, identifiers quoted for the engine:
///
/// ```sql
/// INSERT INTO "public"."items" ("id", "name") VALUES
///   (1, 'first'),
///   (2, NULL);
/// ```
///
/// Values are literals: numbers bare, booleans `TRUE`/`FALSE`, bytes in the engine's hex syntax, decimals
/// bare unless they are `NaN`/`Infinity`, and everything else (text, JSON, dates, UUIDs, arrays in
/// PostgreSQL's `{...}` syntax, non-finite floats) as a string literal the server casts to the column type.
pub struct SqlInsertExporter {
    dialect: &'static dyn Dialect,
    /// The quoted table name, which `begin` turns into `INSERT INTO <table> (<columns>) VALUES`.
    head: String,
    rows_in_statement: usize,
}

impl SqlInsertExporter {
    pub fn new(options: &ExportOptions, engine: EngineKind) -> Result<Self, ExportError> {
        if options.table.table.trim().is_empty() {
            return Err(ExportError::EmptyTableName);
        }
        let dialect = engine_dialect(engine).statements;
        Ok(Self {
            dialect,
            head: qualified_name(dialect, &options.table),
            rows_in_statement: 0,
        })
    }
}

/// A value as a SQL literal of `dialect`: numbers bare, booleans `TRUE`/`FALSE`, bytes in the engine's hex
/// syntax, decimals bare unless they are `NaN`/`Infinity`, and everything else as a string literal the server
/// casts to the column type. Shared with the grid's SQL preview (`edits::inline_statement`).
pub fn sql_literal(dialect: &dyn Dialect, cell: &Cell) -> String {
    match cell {
        Cell::Null => "NULL".to_owned(),
        Cell::Bool(true) => "TRUE".to_owned(),
        Cell::Bool(false) => "FALSE".to_owned(),
        Cell::Int(value) => value.to_string(),
        Cell::Float(value) if value.is_finite() => float_text(*value),
        Cell::Float(value) => dialect.string_literal(&float_text(*value)),
        Cell::Decimal(text) if is_plain_number(text) => text.clone(),
        Cell::Bytes(bytes) => dialect.bytes_literal(bytes),
        Cell::Array(items) => dialect.string_literal(&array_text(items)),
        Cell::Other { text, .. } => dialect.string_literal(text),
        Cell::Decimal(text)
        | Cell::Text(text)
        | Cell::Json(text)
        | Cell::Uuid(text)
        | Cell::Date(text)
        | Cell::Time(text)
        | Cell::Timestamp(text)
        | Cell::TimestampTz(text) => dialect.string_literal(text),
    }
}

/// A value of a row as the statement writes it: its literal, inside the call the dialect binds it through
/// when the server needs one (a MySQL geometry becomes `ST_GeomFromText('POINT(1 2)', 4326)`).
fn value_sql(dialect: &dyn Dialect, cell: &Cell) -> String {
    let (_, param) = dialect.bind(cell, String::new());
    dialect.bind(cell, sql_literal(dialect, &param)).0
}

/// `"schema"."table"`, or only the table when the schema is missing or empty.
fn qualified_name(dialect: &dyn Dialect, table: &TableRef) -> String {
    let quoted = dialect.quote_identifier(&table.table);
    match table.schema.as_deref().filter(|schema| !schema.is_empty()) {
        Some(schema) => format!("{}.{quoted}", dialect.quote_identifier(schema)),
        None => quoted,
    }
}

impl Exporter for SqlInsertExporter {
    fn begin(
        &mut self,
        _out: &mut ExportOutput,
        columns: &[ColumnMeta],
    ) -> Result<(), ExportError> {
        let names: Vec<String> = columns
            .iter()
            .map(|column| self.dialect.quote_identifier(&column.name))
            .collect();
        self.head = format!("INSERT INTO {} ({}) VALUES", self.head, names.join(", "));
        Ok(())
    }

    fn row(&mut self, out: &mut ExportOutput, row: &[Cell]) -> Result<(), ExportError> {
        let values: Vec<String> = row
            .iter()
            .map(|cell| value_sql(self.dialect, cell))
            .collect();
        let lead = if self.rows_in_statement == 0 {
            format!("{}\n  ", self.head)
        } else {
            ",\n  ".to_owned()
        };
        out.write_all(format!("{lead}({})", values.join(", ")).as_bytes())?;
        self.rows_in_statement += 1;
        if self.rows_in_statement == ROWS_PER_INSERT {
            out.write_all(b";\n")?;
            self.rows_in_statement = 0;
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut ExportOutput) -> Result<(), ExportError> {
        if self.rows_in_statement > 0 {
            out.write_all(b";\n")?;
            self.rows_in_statement = 0;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::samples::{
        columns, export, export_text, options, tricky_columns, tricky_row,
    };

    fn options_for(schema: Option<&str>, table: &str) -> ExportOptions {
        ExportOptions {
            table: TableRef {
                schema: schema.map(str::to_owned),
                table: table.to_owned(),
            },
            ..options()
        }
    }

    fn sql(engine: EngineKind, names: &[&str], rows: &[Vec<Cell>]) -> String {
        let mut exporter =
            SqlInsertExporter::new(&options_for(Some("public"), "items"), engine).unwrap();
        export_text(&mut exporter, &columns(names), rows)
    }

    #[test]
    fn postgres_tricky_values_become_literals() {
        let mut exporter =
            SqlInsertExporter::new(&options_for(None, "it\"ems"), EngineKind::Postgres).unwrap();

        let text = export_text(&mut exporter, &tricky_columns(), &[tricky_row()]);

        assert_eq!(
            text,
            "INSERT INTO \"it\"\"ems\" (\"id\", \"quote \"\"name\"\"\", \"comma,semi;tab\t\", \"lines\", \
             \"unicode\", \"nothing\", \"big\", \"doc\", \"raw\", \"ratio\", \"price\") VALUES\n  \
             (1, 'say \"hi\"', 'a,b;c\td', 'one\ntwo\r\nthree', 'ñandú 🦀 <&>', NULL, 9007199254740993, \
             '{\"b\":[1,2],\"a\":12345678901234567890123}', '\\x00abff', 'NaN', \
             12345678901234567890.50);\n"
        );
    }

    #[test]
    fn mysql_quotes_with_backticks_and_escapes_backslashes() {
        let text = sql(
            EngineKind::MySql,
            &["a`b", "c"],
            &[vec![
                Cell::Text(r"it's C:\dir".into()),
                Cell::Bytes(vec![0xff]),
            ]],
        );

        assert_eq!(
            text,
            "INSERT INTO `public`.`items` (`a``b`, `c`) VALUES\n  ('it''s C:\\\\dir', X'ff');\n"
        );
    }

    #[test]
    fn mysql_geometries_are_written_through_st_geomfromtext() {
        let geometry = |text: &str| Cell::Other {
            type_name: "geometry".into(),
            text: text.into(),
        };
        let out = sql(
            EngineKind::MySql,
            &["a", "b"],
            &[vec![
                geometry("SRID=4326;POINT(10 20)"),
                geometry("POINT(1 2)"),
            ]],
        );
        assert_eq!(
            out,
            "INSERT INTO `public`.`items` (`a`, `b`) VALUES\n  \
             (ST_GeomFromText('POINT(10 20)', 4326), ST_GeomFromText('POINT(1 2)'));\n"
        );
    }

    #[test]
    fn statements_hold_at_most_a_hundred_rows() {
        let rows: Vec<Vec<Cell>> = (0..250).map(|id| vec![Cell::Int(id)]).collect();

        let text = sql(EngineKind::Postgres, &["id"], &rows);

        assert_eq!(text.matches("INSERT INTO").count(), 3);
        assert_eq!(text.matches(";\n").count(), 3);
        assert!(text.ends_with("(249);\n"));
        assert!(text.contains("(99);\nINSERT INTO"));
    }

    #[test]
    fn exactly_a_hundred_rows_is_one_statement() {
        let rows: Vec<Vec<Cell>> = (0..100).map(|id| vec![Cell::Int(id)]).collect();

        let text = sql(EngineKind::Postgres, &["id"], &rows);

        assert_eq!(text.matches("INSERT INTO").count(), 1);
        assert!(text.ends_with("(99);\n"));
    }

    #[test]
    fn no_rows_writes_nothing() {
        assert_eq!(sql(EngineKind::Postgres, &["id"], &[]), "");
    }

    #[test]
    fn booleans_arrays_and_infinite_floats() {
        let text = sql(
            EngineKind::Postgres,
            &["a", "b", "c"],
            &[vec![
                Cell::Bool(true),
                Cell::Array(vec![Cell::Int(1), Cell::Null]),
                Cell::Float(f64::NEG_INFINITY),
            ]],
        );

        assert!(
            text.ends_with("(TRUE, '{1,NULL}', '-Infinity');\n"),
            "{text}"
        );
    }

    #[test]
    fn an_empty_table_name_is_rejected() {
        let result = SqlInsertExporter::new(&options_for(None, "  "), EngineKind::Postgres);

        assert!(matches!(result, Err(ExportError::EmptyTableName)));
    }

    #[test]
    fn an_empty_schema_is_left_out() {
        let mut exporter =
            SqlInsertExporter::new(&options_for(Some(""), "t"), EngineKind::Postgres).unwrap();

        let out = export(&mut exporter, &columns(&["a"]), &[vec![Cell::Int(1)]]).unwrap();

        assert!(
            String::from_utf8(out)
                .unwrap()
                .starts_with("INSERT INTO \"t\" (\"a\")")
        );
    }
}
