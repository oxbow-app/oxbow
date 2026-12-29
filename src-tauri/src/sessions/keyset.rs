//! Keyset pagination for table browsing: the next or previous page is read from the order key of the row next
//! to it (`WHERE (sort, key) > (...)`) instead of skipping rows with `OFFSET`, which makes the server read and
//! drop every row before the page. Any page is then as fast as the first, as long as the order is one an
//! index can follow.
//!
//! It only applies where it gives exactly the pages `OFFSET` would: the order must be stable (it ends with the
//! primary key) and no order column may be NULL, since NULLs sort apart from every comparison. Anything else
//! keeps paging by `OFFSET`.
//!
//! The last page is read the same way from the other end: the order reversed, `LIMIT n`, and the rows turned
//! around. Only an exact row count says how many rows it holds and where it starts, so it is asked for only
//! then; before a count the frontend does not offer it, since the page's numbers and its boundaries (which
//! Previous follows) would be guesses.

use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Deserialize;

use crate::domain::{Cell, ColumnMeta, DriverError, Row, SortDirection};
use crate::drivers::{BatchSink, SinkFlow};
use crate::edits::Dialect;

/// Where a page starts when it is read by key: right after or right before the row with this order key, given
/// as the frontend got it in a [`super::BrowseResult`], or at the end of the view.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum KeysetCursor {
    /// The rows after `key`: the next page.
    After { key: Vec<Cell> },
    /// The rows before `key`: the previous page.
    Before { key: Vec<Cell> },
    /// The last `rows` rows of the view: the last page, as long as an `OFFSET` page there would be (what an
    /// exact count leaves for it, or a full page).
    Last { rows: u64 },
}

/// One column of a view's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderColumn {
    pub name: String,
    pub direction: SortDirection,
    /// Whether `ORDER BY` writes the direction: the key columns that only break ties go bare.
    pub explicit: bool,
}

/// Whether pages in `order` can be read by key: it holds a primary key column (so it is stable) and every
/// column is known to be NOT NULL (key columns always are).
pub fn pages_by_key(order: &[OrderColumn], columns: &[ColumnMeta]) -> bool {
    let has_key = order.iter().any(|ordered| {
        columns
            .iter()
            .any(|column| column.name == ordered.name && column.is_primary_key)
    });
    has_key
        && order.iter().all(|ordered| {
            columns.iter().any(|column| {
                column.name == ordered.name
                    && (column.is_primary_key || column.nullable == Some(false))
            })
        })
}

/// `order` read backwards, for the rows before a key: the nearest one comes first.
pub fn reversed(order: &[OrderColumn]) -> Vec<OrderColumn> {
    order
        .iter()
        .map(|ordered| OrderColumn {
            name: ordered.name.clone(),
            direction: match ordered.direction {
                SortDirection::Asc => SortDirection::Desc,
                SortDirection::Desc => SortDirection::Asc,
            },
            explicit: true,
        })
        .collect()
}

/// The rows that come after `key` in `order`, as a condition: `a > ? OR (a = ? AND b > ?) ...`, with `<` for a
/// descending column. Pass the reversed order for the rows before a key. The values are bound, never written
/// into the SQL, and appended to `params`. A key of another length than the order is an error.
pub fn after_key_condition(
    dialect: &dyn Dialect,
    order: &[OrderColumn],
    key: &[Cell],
    params: &mut Vec<Cell>,
) -> Result<String, DriverError> {
    if key.len() != order.len() || order.is_empty() {
        return Err(DriverError::Query {
            message:
                "The page's position no longer matches the table's order. Go to the first page."
                    .into(),
            code: None,
        });
    }
    let mut alternatives = Vec::with_capacity(order.len());
    for (index, ordered) in order.iter().enumerate() {
        let mut terms = Vec::with_capacity(index + 1);
        for (equal, cell) in order[..index].iter().zip(key) {
            terms.push(format!(
                "{} = {}",
                dialect.quote_identifier(&equal.name),
                bound(dialect, cell, params)
            ));
        }
        let operator = match ordered.direction {
            SortDirection::Asc => ">",
            SortDirection::Desc => "<",
        };
        terms.push(format!(
            "{} {operator} {}",
            dialect.quote_identifier(&ordered.name),
            bound(dialect, &key[index], params)
        ));
        alternatives.push(format!("({})", terms.join(" AND ")));
    }
    Ok(alternatives.join(" OR "))
}

/// The SQL for `cell` at the next placeholder, appending the parameter the dialect binds for it.
fn bound(dialect: &dyn Dialect, cell: &Cell, params: &mut Vec<Cell>) -> String {
    let (sql, param) = dialect.bind(cell, dialect.placeholder(params.len() + 1));
    params.push(param);
    sql
}

/// Whether a key read from a row can be sent back as a cursor: no NULL, and only values the server compares
/// in the order it sorts them (not JSON, arrays or engine-specific values such as geometries).
fn comparable(key: &[Cell]) -> bool {
    key.iter().all(|cell| {
        !matches!(
            cell,
            Cell::Null | Cell::Json(_) | Cell::Array(_) | Cell::Other { .. }
        )
    })
}

/// Passes rows on to `inner` and keeps the order key of the first and last of them, which the frontend sends
/// back to read the previous or next page. The key columns are found by name in the result's columns.
pub struct KeyCapture<'a> {
    inner: &'a dyn BatchSink,
    order: &'a [OrderColumn],
    state: Mutex<CaptureState>,
}

#[derive(Default)]
struct CaptureState {
    /// Where each order column is in a row; None until the columns arrived, or when one is missing.
    positions: Option<Vec<usize>>,
    first: Option<Vec<Cell>>,
    last: Option<Vec<Cell>>,
}

impl<'a> KeyCapture<'a> {
    pub fn new(inner: &'a dyn BatchSink, order: &'a [OrderColumn]) -> Self {
        Self {
            inner,
            order,
            state: Mutex::new(CaptureState::default()),
        }
    }

    /// The order keys of the first and last rows passed on, each None when it cannot serve as a cursor.
    pub fn keys(&self) -> (Option<Vec<Cell>>, Option<Vec<Cell>>) {
        let state = self.lock();
        let usable = |key: &Option<Vec<Cell>>| key.clone().filter(|key| comparable(key));
        (usable(&state.first), usable(&state.last))
    }

    /// The state is plain values, so a poisoned lock still holds valid ones.
    fn lock(&self) -> MutexGuard<'_, CaptureState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn key_of(row: &Row, positions: &[usize]) -> Option<Vec<Cell>> {
    positions
        .iter()
        .map(|&position| row.get(position).cloned())
        .collect()
}

impl BatchSink for KeyCapture<'_> {
    fn columns(&self, columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        let positions = self
            .order
            .iter()
            .map(|ordered| {
                columns
                    .iter()
                    .position(|column| column.name == ordered.name)
            })
            .collect();
        self.lock().positions = positions;
        self.inner.columns(columns)
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        {
            let mut state = self.lock();
            if let Some(positions) = state.positions.clone() {
                if state.first.is_none() {
                    state.first = rows.first().and_then(|row| key_of(row, &positions));
                }
                if let Some(row) = rows.last() {
                    state.last = key_of(row, &positions);
                }
            }
        }
        self.inner.rows(rows)
    }
}

/// Keeps the columns and rows a statement sends instead of passing them on, so the rows of a page read
/// backwards can be turned around before the frontend gets them.
#[derive(Default)]
pub struct CollectedRows {
    state: Mutex<(Vec<ColumnMeta>, Vec<Row>)>,
}

impl CollectedRows {
    /// The columns, and the rows in the order they arrived.
    pub fn take(&self) -> (Vec<ColumnMeta>, Vec<Row>) {
        std::mem::take(&mut *self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl BatchSink for CollectedRows {
    fn columns(&self, columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).0 = columns;
        Ok(())
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .1
            .extend(rows);
        Ok(SinkFlow::Continue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::contract::RecordingSink;
    use crate::edits::{MYSQL_STATEMENTS, POSTGRES_STATEMENTS, SQLITE_STATEMENTS};

    fn column(name: &str, key: bool, nullable: Option<bool>) -> ColumnMeta {
        ColumnMeta {
            name: name.into(),
            type_name: "int8".into(),
            nullable,
            is_primary_key: key,
            source: None,
        }
    }

    fn order(columns: &[(&str, SortDirection)]) -> Vec<OrderColumn> {
        columns
            .iter()
            .map(|(name, direction)| OrderColumn {
                name: (*name).into(),
                direction: *direction,
                explicit: true,
            })
            .collect()
    }

    #[test]
    fn a_key_order_pages_by_key_unless_a_column_may_be_null() {
        let columns = [
            column("id", true, Some(false)),
            column("total", false, Some(false)),
            column("note", false, Some(true)),
            column("unknown", false, None),
        ];
        let by = |names: &[&str]| {
            let order: Vec<_> = names
                .iter()
                .map(|name| (*name, SortDirection::Asc))
                .collect();
            pages_by_key(&super::tests::order(&order), &columns)
        };

        assert!(by(&["id"]));
        assert!(by(&["total", "id"]));
        assert!(!by(&["note", "id"]));
        assert!(!by(&["unknown", "id"]));
        // Without the key the order is not stable.
        assert!(!by(&["total"]));
    }

    #[test]
    fn the_condition_expands_each_column_after_the_ones_before_it() {
        let order = order(&[("total", SortDirection::Desc), ("id", SortDirection::Asc)]);
        let mut params = Vec::new();

        let sql = after_key_condition(
            POSTGRES_STATEMENTS,
            &order,
            &[Cell::Int(40), Cell::Int(7)],
            &mut params,
        )
        .unwrap();

        assert_eq!(sql, "(\"total\" < $1) OR (\"total\" = $2 AND \"id\" > $3)");
        assert_eq!(params, vec![Cell::Int(40), Cell::Int(40), Cell::Int(7)]);
    }

    #[test]
    fn mysql_binds_the_same_values_with_question_marks() {
        let order = order(&[("id", SortDirection::Asc)]);
        let mut params = Vec::new();

        let sql = after_key_condition(
            MYSQL_STATEMENTS,
            &order,
            &[Cell::Text("a'b".into())],
            &mut params,
        )
        .unwrap();

        assert_eq!(sql, "(`id` > ?)");
        assert_eq!(params, vec![Cell::Text("a'b".into())]);
    }

    #[test]
    fn reading_backwards_flips_every_direction() {
        let order = order(&[("total", SortDirection::Desc), ("id", SortDirection::Asc)]);

        assert_eq!(
            reversed(&order),
            super::tests::order(&[("total", SortDirection::Asc), ("id", SortDirection::Desc)])
        );
    }

    #[test]
    fn the_last_page_cursor_reads_as_the_frontend_sends_it() {
        let cursor: KeysetCursor = serde_json::from_str(r#"{"kind":"last","rows":12}"#).unwrap();

        assert_eq!(cursor, KeysetCursor::Last { rows: 12 });
    }

    #[test]
    fn a_key_of_another_length_is_an_error() {
        let order = order(&[("id", SortDirection::Asc)]);

        let result = after_key_condition(
            SQLITE_STATEMENTS,
            &order,
            &[Cell::Int(1), Cell::Int(2)],
            &mut Vec::new(),
        );

        assert!(matches!(result, Err(DriverError::Query { .. })));
    }

    #[test]
    fn the_capture_keeps_the_keys_of_the_first_and_last_rows() {
        let order = order(&[("total", SortDirection::Asc), ("id", SortDirection::Asc)]);
        let recording = RecordingSink::default();
        let capture = KeyCapture::new(&recording, &order);
        capture
            .columns(vec![
                column("id", true, Some(false)),
                column("name", false, None),
                column("total", false, Some(false)),
            ])
            .unwrap();
        let row =
            |id: i64, total: i64| vec![Cell::Int(id), Cell::Text("x".into()), Cell::Int(total)];

        capture.rows(vec![row(1, 10), row(2, 20)]).unwrap();
        capture.rows(vec![row(3, 30)]).unwrap();

        assert_eq!(
            capture.keys(),
            (
                Some(vec![Cell::Int(10), Cell::Int(1)]),
                Some(vec![Cell::Int(30), Cell::Int(3)])
            )
        );
    }

    #[test]
    fn a_key_holding_null_or_json_is_no_cursor() {
        let order = order(&[("data", SortDirection::Asc)]);
        let recording = RecordingSink::default();
        let capture = KeyCapture::new(&recording, &order);
        capture
            .columns(vec![column("data", true, Some(false))])
            .unwrap();

        capture
            .rows(vec![vec![Cell::Json("{}".into())], vec![Cell::Null]])
            .unwrap();

        assert_eq!(capture.keys(), (None, None));
    }
}
