//! Sorting a buffered editor result in memory: the order of `Cell`s, and the row positions a sort shows.

mod collation;
mod moment;
mod number;
mod sort_value;
mod sorted_order;

pub use sorted_order::{ColumnOrder, compare_cells, sorted_order};
