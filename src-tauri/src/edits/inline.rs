use crate::dialects::engine_dialect;
use crate::domain::{Cell, EngineKind};

use super::builder::build_in;
use super::dialect::Dialect;
use super::{EditError, PendingChange, Statement, TableRef};

/// Writes one value as a SQL literal of the dialect (see `export::sql_literal`).
pub type LiteralWriter = fn(&dyn Dialect, &Cell) -> String;

/// The statement of `change` with every parameter written inline as a literal, for showing the user what
/// will run. Never executed: the statements that run keep their values as parameters.
pub fn inline_statement(
    engine: EngineKind,
    table: &TableRef,
    change: &PendingChange,
    literal: LiteralWriter,
) -> Result<String, EditError> {
    let inner = engine_dialect(engine).statements;
    let changes = std::slice::from_ref(change);
    let statement = only(build_in(inner, table, changes)?);
    let inline = InlineDialect {
        inner,
        params: &statement.params,
        literal,
    };
    Ok(only(build_in(&inline, table, changes)?).sql)
}

fn only(statements: Vec<Statement>) -> Statement {
    statements
        .into_iter()
        .next()
        .expect("the builder returns one statement per change")
}

/// A dialect whose placeholder `n` is the literal of parameter `n` of an already built statement. The
/// builder numbers placeholders by parameter position on every engine, so the same change built again
/// through this dialect puts each value where its placeholder was.
struct InlineDialect<'a> {
    inner: &'a dyn Dialect,
    params: &'a [Cell],
    literal: LiteralWriter,
}

impl Dialect for InlineDialect<'_> {
    fn quote_identifier(&self, name: &str) -> String {
        self.inner.quote_identifier(name)
    }

    fn placeholder(&self, index: usize) -> String {
        match index.checked_sub(1).and_then(|i| self.params.get(i)) {
            Some(cell) => (self.literal)(self.inner, cell),
            None => self.inner.placeholder(index),
        }
    }

    fn string_literal(&self, text: &str) -> String {
        self.inner.string_literal(text)
    }

    fn bytes_literal(&self, bytes: &[u8]) -> String {
        self.inner.bytes_literal(bytes)
    }

    fn insert_defaults(&self, table_sql: &str) -> String {
        self.inner.insert_defaults(table_sql)
    }

    /// The inner dialect's wrapping around the literal, so the preview shows the call that runs.
    fn bind(&self, cell: &Cell, placeholder: String) -> (String, Cell) {
        self.inner.bind(cell, placeholder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quoted(dialect: &dyn Dialect, cell: &Cell) -> String {
        match cell {
            Cell::Null => "NULL".to_owned(),
            Cell::Int(value) => value.to_string(),
            Cell::Text(text) => dialect.string_literal(text),
            other => format!("{other:?}"),
        }
    }

    fn table() -> TableRef {
        TableRef {
            schema: None,
            table: "t".into(),
        }
    }

    #[test]
    fn placeholders_become_literals_in_parameter_order() {
        let change = PendingChange::Update {
            key: vec![("id".into(), Cell::Int(7))],
            set: vec![
                ("a".into(), Cell::Text("x".into())),
                ("b".into(), Cell::Null),
            ],
            defaults: Vec::new(),
        };

        let sql = inline_statement(EngineKind::Postgres, &table(), &change, quoted).unwrap();

        assert_eq!(
            sql,
            r#"UPDATE "t" SET "a" = 'x', "b" = NULL WHERE "id" = 7"#
        );
    }

    #[test]
    fn a_wrapped_value_shows_its_call_around_the_literal() {
        let change = PendingChange::Update {
            key: vec![("id".into(), Cell::Int(7))],
            set: vec![(
                "g".into(),
                Cell::Other {
                    type_name: "geometry".into(),
                    text: "SRID=4326;POINT(10 20)".into(),
                },
            )],
            defaults: Vec::new(),
        };

        let sql = inline_statement(EngineKind::MySql, &table(), &change, quoted).unwrap();

        assert_eq!(
            sql,
            "UPDATE `t` SET `g` = ST_GeomFromText('POINT(10 20)', 4326) WHERE `id` = 7"
        );
    }

    #[test]
    fn an_identifier_that_looks_like_a_placeholder_is_left_alone() {
        let change = PendingChange::Insert {
            values: vec![("?".into(), Cell::Int(1))],
        };

        let sql = inline_statement(EngineKind::MySql, &table(), &change, quoted).unwrap();

        assert_eq!(sql, "INSERT INTO `t` (`?`) VALUES (1)");
    }

    #[test]
    fn an_invalid_change_is_an_error() {
        let change = PendingChange::Delete { key: Vec::new() };

        let result = inline_statement(EngineKind::Postgres, &table(), &change, quoted);

        assert_eq!(result, Err(EditError::MissingKey));
    }
}
