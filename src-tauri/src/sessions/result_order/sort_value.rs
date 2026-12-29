//! One cell as a sort sees it.

use std::cmp::Ordering;

use crate::domain::Cell;

use super::collation::compare_text;
use super::moment::Moment;
use super::number::Number;

/// A cell read once for sorting, borrowing its text, so a sort compares without parsing again.
///
/// Values of one kind compare by meaning: numbers by value (integers, floats and decimals with each other),
/// dates and timestamps in time, text with [`compare_text`], booleans `false` before `true`, bytes and arrays
/// element by element. A column of mixed kinds (common in SQLite) never fails: kinds sort in a fixed order,
/// booleans, numbers, dates and timestamps, times, text, bytes, arrays, and then `NULL`, which is greater than
/// every value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum SortValue<'a> {
    Bool(bool),
    Number(Number<'a>),
    Moment(Moment<'a>),
    /// `time` and `timetz`, by their text (`HH:MM:SS`, which orders in time).
    Time(&'a str),
    /// Text, JSON, UUIDs and types Oxbow does not map.
    Text(&'a str),
    Bytes(&'a [u8]),
    Array(&'a [Cell]),
    Null,
}

impl<'a> SortValue<'a> {
    pub(super) fn of(cell: &'a Cell) -> Self {
        match cell {
            Cell::Null => SortValue::Null,
            Cell::Bool(value) => SortValue::Bool(*value),
            Cell::Int(value) => SortValue::Number(Number::Int(*value)),
            Cell::Float(value) => SortValue::Number(Number::Float(*value)),
            Cell::Decimal(text) => SortValue::Number(Number::decimal(text)),
            Cell::Date(text) | Cell::Timestamp(text) => SortValue::Moment(Moment::local(text)),
            Cell::TimestampTz(text) => SortValue::Moment(Moment::zoned(text)),
            Cell::Time(text) => SortValue::Time(text),
            Cell::Text(text) | Cell::Json(text) | Cell::Uuid(text) => SortValue::Text(text),
            Cell::Other { text, .. } => SortValue::Text(text),
            Cell::Bytes(bytes) => SortValue::Bytes(bytes),
            Cell::Array(items) => SortValue::Array(items),
        }
    }

    /// The ascending order; `NULL` is last.
    pub(super) fn compare(&self, other: &Self) -> Ordering {
        match (self, other) {
            (SortValue::Bool(a), SortValue::Bool(b)) => a.cmp(b),
            (SortValue::Number(a), SortValue::Number(b)) => a.compare(b),
            (SortValue::Moment(a), SortValue::Moment(b)) => a.compare(b),
            (SortValue::Time(a), SortValue::Time(b)) => a.cmp(b),
            (SortValue::Text(a), SortValue::Text(b)) => compare_text(a, b),
            (SortValue::Bytes(a), SortValue::Bytes(b)) => a.cmp(b),
            (SortValue::Array(a), SortValue::Array(b)) => compare_arrays(a, b),
            _ => self.kind().cmp(&other.kind()),
        }
    }

    fn kind(&self) -> u8 {
        match self {
            SortValue::Bool(_) => 0,
            SortValue::Number(_) => 1,
            SortValue::Moment(_) => 2,
            SortValue::Time(_) => 3,
            SortValue::Text(_) => 4,
            SortValue::Bytes(_) => 5,
            SortValue::Array(_) => 6,
            SortValue::Null => 7,
        }
    }
}

/// Element by element; a shorter array that is a prefix of a longer one comes first.
fn compare_arrays(a: &[Cell], b: &[Cell]) -> Ordering {
    a.iter()
        .zip(b)
        .map(|(a, b)| SortValue::of(a).compare(&SortValue::of(b)))
        .find(|ordering| ordering.is_ne())
        .unwrap_or_else(|| a.len().cmp(&b.len()))
}
