//! A table tab's filter that selects rows by their key, written in the engine's SQL: for the rows an agent's
//! proposal touches, or the row a foreign key points at (and the rows pointing back at one).

use crate::domain::{Cell, EngineKind};
use crate::export::sql_literal;

use crate::dialects::engine_dialect;

use super::dialect::Dialect;

/// One column of a row's key and its value.
pub type KeyValue = (String, Cell);

/// A condition selecting the rows with these keys: `"id" IN (1, 2)` when every key has one column,
/// `("a" = 1 AND "b" = 'x') OR (...)` for composite ones, and `"a" = 1 AND "b" = 'x'` for a single composite
/// key. A NULL value matches with `IS NULL`. `None` without keys.
pub fn key_filter(engine: EngineKind, keys: &[&[KeyValue]]) -> Option<String> {
    let dialect = engine_dialect(engine).statements;
    let first = keys.first()?;
    if let [(column, _)] = first
        && keys.iter().all(|key| key.len() == 1)
        && keys.iter().all(|key| !matches!(key[0].1, Cell::Null))
    {
        let values: Vec<String> = keys
            .iter()
            .map(|key| key_literal(dialect, &key[0].1))
            .collect();
        return Some(format!(
            "{} IN ({})",
            dialect.quote_identifier(column),
            values.join(", ")
        ));
    }
    if let [key] = keys {
        return Some(key_terms(dialect, key));
    }
    let rows: Vec<String> = keys
        .iter()
        .map(|key| format!("({})", key_terms(dialect, key)))
        .collect();
    Some(rows.join(" OR "))
}

/// `"a" = 1 AND "b" IS NULL`.
fn key_terms(dialect: &dyn Dialect, key: &[KeyValue]) -> String {
    let terms: Vec<String> = key
        .iter()
        .map(|(column, cell)| {
            let column = dialect.quote_identifier(column);
            match cell {
                Cell::Null => format!("{column} IS NULL"),
                cell => format!("{column} = {}", key_literal(dialect, cell)),
            }
        })
        .collect();
    terms.join(" AND ")
}

/// A value as a literal for a table tab's filter, which runs in the user's own session.
pub fn filter_literal(dialect: &dyn Dialect, cell: &Cell) -> String {
    key_literal(dialect, cell)
}

fn key_literal(dialect: &dyn Dialect, cell: &Cell) -> String {
    dialect.session_literal(sql_literal(dialect, cell))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(pairs: &[(&str, Cell)]) -> Vec<KeyValue> {
        pairs
            .iter()
            .map(|(column, cell)| ((*column).to_owned(), cell.clone()))
            .collect()
    }

    #[test]
    fn one_column_keys_become_an_in_list() {
        let a = key(&[("id", Cell::Int(1))]);
        let b = key(&[("id", Cell::Int(7))]);
        assert_eq!(
            key_filter(EngineKind::Postgres, &[&a, &b]).as_deref(),
            Some(r#""id" IN (1, 7)"#)
        );
        assert_eq!(
            key_filter(EngineKind::MySql, &[&a]).as_deref(),
            Some("`id` IN (1)")
        );
    }

    #[test]
    fn a_single_composite_key_is_one_condition() {
        let row = key(&[
            ("tenant", Cell::Int(3)),
            ("code", Cell::Text("it's".into())),
        ]);
        assert_eq!(
            key_filter(EngineKind::Sqlite, &[&row]).as_deref(),
            Some(r#""tenant" = 3 AND "code" = 'it''s'"#)
        );
    }

    #[test]
    fn several_composite_keys_join_each_row_with_or() {
        let a = key(&[("a", Cell::Int(1)), ("b", Cell::Text("x".into()))]);
        let b = key(&[("a", Cell::Int(2)), ("b", Cell::Text("y".into()))]);
        assert_eq!(
            key_filter(EngineKind::Postgres, &[&a, &b]).as_deref(),
            Some(r#"("a" = 1 AND "b" = 'x') OR ("a" = 2 AND "b" = 'y')"#)
        );
    }

    #[test]
    fn a_null_value_matches_with_is_null() {
        let row = key(&[("parent_id", Cell::Null)]);
        assert_eq!(
            key_filter(EngineKind::Postgres, &[&row]).as_deref(),
            Some(r#""parent_id" IS NULL"#)
        );
    }

    #[test]
    fn a_backslash_in_postgres_text_uses_an_escape_string() {
        let row = key(&[("path", Cell::Text(r"a\b".into()))]);
        assert_eq!(
            key_filter(EngineKind::Postgres, &[&row]).as_deref(),
            Some(r#""path" IN (E'a\\b')"#)
        );
    }

    #[test]
    fn no_keys_need_no_filter() {
        assert_eq!(key_filter(EngineKind::Postgres, &[]), None);
    }
}
