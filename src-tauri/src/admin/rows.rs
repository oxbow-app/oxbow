//! Running the catalog reads of administration and reading their cells.
//!
//! The reads return a handful of rows (sessions, users, grants), so they are collected whole. Each engine's
//! SQL casts its columns to plain types, but the readers still accept the neighbouring variants (an `Int`
//! flag from MySQL, a `Decimal` count) so a driver's mapping choice cannot break them.

use std::sync::Mutex;

use crate::domain::{Cell, ColumnMeta, DriverError, Row};
use crate::drivers::{BatchSink, Session, SinkFlow};

/// Keeps every row of a statement.
#[derive(Default)]
pub(super) struct CollectRows {
    rows: Mutex<Vec<Row>>,
}

impl CollectRows {
    pub(super) fn into_rows(self) -> Vec<Row> {
        self.rows
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl BatchSink for CollectRows {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        self.rows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(rows);
        Ok(SinkFlow::Continue)
    }
}

/// The rows of `sql` run on `session` with `params`.
pub(super) async fn query_rows(
    session: &dyn Session,
    sql: &str,
    params: &[Cell],
) -> Result<Vec<Row>, DriverError> {
    let sink = CollectRows::default();
    session.execute(sql, params, &sink).await?;
    Ok(sink.into_rows())
}

/// The cell at `index` as text; `None` for `NULL` or a missing column.
pub(super) fn text(row: &Row, index: usize) -> Option<String> {
    row.get(index).and_then(cell_text)
}

fn cell_text(cell: &Cell) -> Option<String> {
    match cell {
        Cell::Null => None,
        Cell::Text(text) | Cell::Decimal(text) | Cell::Json(text) | Cell::Uuid(text) => {
            Some(text.clone())
        }
        Cell::Bytes(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        Cell::Int(value) => Some(value.to_string()),
        Cell::Other { text, .. } => Some(text.clone()),
        other => Some(format!("{other:?}")),
    }
}

/// The cell at `index` as an integer; `None` for `NULL` or something that is not one.
pub(super) fn int(row: &Row, index: usize) -> Option<i64> {
    match row.get(index)? {
        Cell::Int(value) => Some(*value),
        // Seconds can come back as a float on some versions; whole seconds are what is shown.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a duration in seconds is far inside i64"
        )]
        Cell::Float(value) => Some(value.trunc() as i64),
        Cell::Decimal(text) | Cell::Text(text) => text.split('.').next()?.trim().parse().ok(),
        _ => None,
    }
}

/// The cell at `index` as a flag: a boolean, a non-zero number, or `Y`/`t`/`true` text.
pub(super) fn flag(row: &Row, index: usize) -> Option<bool> {
    match row.get(index)? {
        Cell::Bool(value) => Some(*value),
        Cell::Int(value) => Some(*value != 0),
        Cell::Text(text) => Some(matches!(
            text.to_ascii_lowercase().as_str(),
            "y" | "t" | "true" | "1"
        )),
        _ => None,
    }
}

/// The cell at `index` as a list of text: an array, or nothing for `NULL`.
pub(super) fn text_list(row: &Row, index: usize) -> Vec<String> {
    let Some(Cell::Array(items)) = row.get(index) else {
        return Vec::new();
    };
    items.iter().filter_map(cell_text).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_from_any_numeric_variant() {
        let row = vec![
            Cell::Int(4),
            Cell::Decimal("12.75".into()),
            Cell::Float(3.9),
            Cell::Null,
        ];

        assert_eq!(
            (int(&row, 0), int(&row, 1), int(&row, 2), int(&row, 3)),
            (Some(4), Some(12), Some(3), None)
        );
    }

    #[test]
    fn flags_read_from_booleans_numbers_and_mysql_letters() {
        let row = vec![Cell::Bool(true), Cell::Int(0), Cell::Text("Y".into())];

        assert_eq!(
            (flag(&row, 0), flag(&row, 1), flag(&row, 2)),
            (Some(true), Some(false), Some(true))
        );
    }

    #[test]
    fn a_null_list_is_empty() {
        let row = vec![
            Cell::Null,
            Cell::Array(vec![Cell::Text("a".into()), Cell::Text("b".into())]),
        ];

        assert!(text_list(&row, 0).is_empty());
        assert_eq!(text_list(&row, 1), ["a", "b"]);
    }
}
