//! A cheap estimate of the memory one buffered row takes, for the results' memory budget.

use std::mem::size_of;

use crate::domain::{Cell, Row};

/// About what `row` occupies in memory: the row's vector, one inline [`Cell`] per value, and the heap payload
/// of each value (string and byte lengths, nested array cells). It reads lengths only, so it costs one pass
/// over the cells and no allocation. It is not exact: allocator rounding and spare capacity are left out, so
/// it errs low by a small, steady fraction, which a budget measured in hundreds of megabytes absorbs.
pub fn estimated_row_bytes(row: &Row) -> u64 {
    let bytes = size_of::<Row>() + row.iter().map(cell_bytes).sum::<usize>();
    u64::try_from(bytes).unwrap_or(u64::MAX)
}

/// The inline size of a cell plus what it points to on the heap.
fn cell_bytes(cell: &Cell) -> usize {
    size_of::<Cell>() + heap_bytes(cell)
}

fn heap_bytes(cell: &Cell) -> usize {
    match cell {
        Cell::Null | Cell::Bool(_) | Cell::Int(_) | Cell::Float(_) => 0,
        Cell::Decimal(text)
        | Cell::Text(text)
        | Cell::Json(text)
        | Cell::Uuid(text)
        | Cell::Date(text)
        | Cell::Time(text)
        | Cell::Timestamp(text)
        | Cell::TimestampTz(text) => text.len(),
        Cell::Bytes(bytes) => bytes.len(),
        Cell::Array(cells) => cells.iter().map(cell_bytes).sum(),
        Cell::Other { type_name, text } => type_name.len() + text.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_size_values_cost_only_their_cell() {
        let row = vec![Cell::Int(1), Cell::Null, Cell::Bool(true)];

        assert_eq!(
            estimated_row_bytes(&row),
            u64::try_from(size_of::<Row>() + 3 * size_of::<Cell>()).unwrap()
        );
    }

    #[test]
    fn text_and_bytes_add_their_length() {
        let small = estimated_row_bytes(&vec![Cell::Text(String::new())]);

        assert_eq!(
            estimated_row_bytes(&vec![Cell::Text("x".repeat(1_000))]),
            small + 1_000
        );
        assert_eq!(
            estimated_row_bytes(&vec![Cell::Bytes(vec![0; 64])]),
            small + 64
        );
    }

    #[test]
    fn array_elements_count_as_cells() {
        let empty = estimated_row_bytes(&vec![Cell::Array(Vec::new())]);
        let two = estimated_row_bytes(&vec![Cell::Array(vec![
            Cell::Int(1),
            Cell::Text("ab".into()),
        ])]);

        assert_eq!(
            two,
            empty + u64::try_from(2 * size_of::<Cell>() + 2).unwrap()
        );
    }
}
