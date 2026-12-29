//! The order a sort shows a buffered result in, as row positions.

use std::cmp::Ordering;

use crate::domain::{Cell, Row, SortDirection};

use super::sort_value::SortValue;

/// One key of a sort over a buffered result, by column position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnOrder {
    pub column: usize,
    pub direction: SortDirection,
}

/// Compares two cells the way a sort in `direction` orders them.
///
/// `NULL` sorts last when ascending and first when descending, as PostgreSQL does by default: it is greater
/// than every value, and descending reverses the whole order. Values of different kinds in one column compare
/// by kind, so no pair of cells fails (see `SortValue`).
pub fn compare_cells(a: &Cell, b: &Cell, direction: SortDirection) -> Ordering {
    directed(SortValue::of(a).compare(&SortValue::of(b)), direction)
}

/// The positions of `rows` in the order `keys` sort them, most significant key first. Rows that tie on every
/// key keep the order they came in (the sort is stable), so they stay in the database's order.
///
/// Each key column is read once into `SortValue`s, which borrow from the rows: the rows themselves are never
/// copied or moved. A key past a row's end reads as `NULL`.
pub fn sorted_order(rows: &[Row], keys: &[ColumnOrder]) -> Vec<usize> {
    let values: Vec<Vec<SortValue<'_>>> = keys
        .iter()
        .map(|key| {
            rows.iter()
                .map(|row| row.get(key.column).map_or(SortValue::Null, SortValue::of))
                .collect()
        })
        .collect();
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| {
        keys.iter()
            .zip(&values)
            .map(|(key, column)| directed(column[a].compare(&column[b]), key.direction))
            .find(|ordering| ordering.is_ne())
            .unwrap_or(Ordering::Equal)
    });
    order
}

fn directed(ordering: Ordering, direction: SortDirection) -> Ordering {
    match direction {
        SortDirection::Asc => ordering,
        SortDirection::Desc => ordering.reverse(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASC: SortDirection = SortDirection::Asc;
    const DESC: SortDirection = SortDirection::Desc;

    fn sorted(mut cells: Vec<Cell>, direction: SortDirection) -> Vec<Cell> {
        cells.sort_by(|a, b| compare_cells(a, b, direction));
        cells
    }

    fn text(value: &str) -> Cell {
        Cell::Text(value.into())
    }

    #[test]
    fn nulls_sort_last_ascending_and_first_descending() {
        let cells = vec![Cell::Int(2), Cell::Null, Cell::Int(1)];

        assert_eq!(
            sorted(cells.clone(), ASC),
            [Cell::Int(1), Cell::Int(2), Cell::Null]
        );
        assert_eq!(
            sorted(cells, DESC),
            [Cell::Null, Cell::Int(2), Cell::Int(1)]
        );
    }

    #[test]
    fn numbers_compare_as_numbers_not_as_text() {
        let cells = vec![
            Cell::Int(10),
            Cell::Decimal("9.5".into()),
            Cell::Float(-1.0),
            Cell::Int(2),
        ];

        assert_eq!(
            sorted(cells, ASC),
            [
                Cell::Float(-1.0),
                Cell::Int(2),
                Cell::Decimal("9.5".into()),
                Cell::Int(10)
            ]
        );
    }

    #[test]
    fn dates_and_timestamps_sort_in_time() {
        let cells = vec![
            Cell::TimestampTz("2026-10-21T09:00:00+00:00".into()),
            Cell::TimestampTz("2026-10-21T10:00:00+02:00".into()),
        ];

        assert_eq!(
            sorted(cells, ASC)[0],
            Cell::TimestampTz("2026-10-21T10:00:00+02:00".into())
        );
        assert_eq!(
            compare_cells(
                &Cell::Date("2025-12-31".into()),
                &Cell::Date("2026-01-01".into()),
                ASC
            ),
            Ordering::Less
        );
    }

    #[test]
    fn text_ignores_case_before_breaking_ties() {
        assert_eq!(
            sorted(vec![text("b"), text("B"), text("a")], ASC),
            [text("a"), text("B"), text("b")]
        );
    }

    #[test]
    fn booleans_and_bytes_have_their_own_order() {
        assert_eq!(
            sorted(vec![Cell::Bool(true), Cell::Bool(false)], ASC),
            [Cell::Bool(false), Cell::Bool(true)]
        );
        assert_eq!(
            sorted(vec![Cell::Bytes(vec![2]), Cell::Bytes(vec![1, 9])], ASC),
            [Cell::Bytes(vec![1, 9]), Cell::Bytes(vec![2])]
        );
    }

    #[test]
    fn mixed_kinds_in_one_column_sort_by_kind_without_failing() {
        let cells = vec![
            text("x"),
            Cell::Null,
            Cell::Bytes(vec![0]),
            Cell::Int(5),
            Cell::Array(vec![Cell::Int(1)]),
            Cell::Bool(true),
            Cell::Date("2026-01-01".into()),
            Cell::Other {
                type_name: "point".into(),
                text: "(1,2)".into(),
            },
        ];

        let ascending = sorted(cells, ASC);

        assert_eq!(ascending[0], Cell::Bool(true));
        assert_eq!(ascending[1], Cell::Int(5));
        assert_eq!(ascending[2], Cell::Date("2026-01-01".into()));
        assert_eq!(ascending[7], Cell::Null);
    }

    #[test]
    fn arrays_compare_element_by_element() {
        let short = Cell::Array(vec![Cell::Int(1)]);
        let long = Cell::Array(vec![Cell::Int(1), Cell::Int(0)]);
        let bigger = Cell::Array(vec![Cell::Int(2)]);

        assert_eq!(compare_cells(&short, &long, ASC), Ordering::Less);
        assert_eq!(compare_cells(&long, &bigger, ASC), Ordering::Less);
    }

    #[test]
    fn rows_that_tie_keep_the_order_they_came_in() {
        let rows: Vec<Row> = vec![
            vec![Cell::Int(1), text("b")],
            vec![Cell::Int(0), text("a")],
            vec![Cell::Int(1), text("a")],
            vec![Cell::Int(0), text("a")],
        ];
        let by_first = [ColumnOrder {
            column: 0,
            direction: ASC,
        }];

        assert_eq!(sorted_order(&rows, &by_first), [1, 3, 0, 2]);
    }

    #[test]
    fn later_keys_order_the_rows_the_first_key_ties() {
        let rows: Vec<Row> = vec![
            vec![Cell::Int(1), text("a")],
            vec![Cell::Int(0), text("z")],
            vec![Cell::Int(1), text("b")],
        ];
        let keys = [
            ColumnOrder {
                column: 0,
                direction: DESC,
            },
            ColumnOrder {
                column: 1,
                direction: DESC,
            },
        ];

        assert_eq!(sorted_order(&rows, &keys), [2, 0, 1]);
    }

    #[test]
    fn a_key_past_the_end_of_a_row_reads_as_null() {
        let rows: Vec<Row> = vec![vec![], vec![Cell::Int(1)]];
        let key = [ColumnOrder {
            column: 0,
            direction: ASC,
        }];

        assert_eq!(sorted_order(&rows, &key), [1, 0]);
    }
}
