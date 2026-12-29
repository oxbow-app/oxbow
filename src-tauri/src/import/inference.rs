//! The column type a new table gets for a file column, from the values in it. Text is read the way a
//! person would: `42` is an integer, `19.99` a decimal, `2026-10-21` a date. A number with a leading zero
//! (`007`, a zip code) stays text, so no digit is lost.

use jiff::civil::{Date, DateTime, Time};
use serde::Serialize;

use crate::domain::Cell;

/// The kind of value a column holds, from the narrowest to the widest that fits every value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ValueKind {
    /// Fits 32 bits.
    Integer,
    /// Fits 64 bits.
    BigInteger,
    /// Exact, with a fraction or too big for 64 bits.
    Decimal,
    /// With an exponent (`1e-3`), or a double from the file.
    Float,
    Boolean,
    Date,
    Time,
    /// Date and time without an offset.
    Timestamp,
    /// Date and time with an offset or `Z`.
    TimestampTz,
    /// A JSON array or object (from a JSON file).
    Json,
    Text,
}

/// What a column's values have shown so far.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnProfile {
    kind: Option<ValueKind>,
    /// The most digits before the decimal point, for an exact type that fits them.
    pub integer_digits: u32,
    /// The most digits after the decimal point.
    pub scale: u32,
    /// The most digits of a fraction of a second.
    pub fractional_seconds: u32,
    /// The longest text, in characters.
    pub max_length: usize,
}

impl ColumnProfile {
    /// Widens the profile to fit `cell`. `NULL` fits anything.
    pub fn observe(&mut self, cell: &Cell) {
        let Some(kind) = self.kind_of(cell) else {
            return;
        };
        if let Some(text) = cell_text(cell) {
            self.max_length = self.max_length.max(text.chars().count());
        }
        self.kind = Some(match self.kind {
            None => kind,
            Some(current) => widen(current, kind),
        });
    }

    /// The narrowest kind that fits every value seen; text for a column with none.
    pub fn kind(&self) -> ValueKind {
        self.kind.unwrap_or(ValueKind::Text)
    }

    fn kind_of(&mut self, cell: &Cell) -> Option<ValueKind> {
        let kind = match cell {
            Cell::Null => return None,
            Cell::Bool(_) => ValueKind::Boolean,
            Cell::Int(value) => {
                self.integer_digits = self.integer_digits.max(digits(value.unsigned_abs()));
                integer_kind(*value)
            }
            Cell::Float(_) => ValueKind::Float,
            Cell::Decimal(text) | Cell::Text(text) => self.classify(text),
            Cell::Json(_) => ValueKind::Json,
            Cell::Date(_) => ValueKind::Date,
            Cell::Time(text) => {
                self.note_fraction(text);
                ValueKind::Time
            }
            Cell::Timestamp(text) => {
                self.note_fraction(text);
                ValueKind::Timestamp
            }
            Cell::TimestampTz(text) => {
                self.note_fraction(text);
                ValueKind::TimestampTz
            }
            Cell::Bytes(_) | Cell::Uuid(_) | Cell::Array(_) | Cell::Other { .. } => ValueKind::Text,
        };
        Some(kind)
    }

    /// The kind of a value written as text.
    fn classify(&mut self, text: &str) -> ValueKind {
        if let Some((integer, fraction)) = split_number(text) {
            self.integer_digits = self.integer_digits.max(integer.len() as u32);
            let Some(fraction) = fraction else {
                return text.parse::<i64>().map_or(ValueKind::Decimal, integer_kind);
            };
            self.scale = self.scale.max(fraction.len() as u32);
            return ValueKind::Decimal;
        }
        if is_scientific(text) {
            return ValueKind::Float;
        }
        if text.eq_ignore_ascii_case("true") || text.eq_ignore_ascii_case("false") {
            return ValueKind::Boolean;
        }
        if text.parse::<Date>().is_ok() && text.len() == 10 {
            return ValueKind::Date;
        }
        if has_date_and_time(text) {
            if text.parse::<DateTime>().is_ok() && !has_offset(text) {
                self.note_fraction(text);
                return ValueKind::Timestamp;
            }
            if text.parse::<jiff::Timestamp>().is_ok() {
                self.note_fraction(text);
                return ValueKind::TimestampTz;
            }
        }
        // After the timestamps: jiff also reads the time of `2026-10-21 10:00` as a time.
        if text.contains(':') && text.parse::<Time>().is_ok() {
            self.note_fraction(text);
            return ValueKind::Time;
        }
        ValueKind::Text
    }

    fn note_fraction(&mut self, text: &str) {
        let Some((_, after)) = text.rsplit_once('.') else {
            return;
        };
        let digits = after.bytes().take_while(u8::is_ascii_digit).count() as u32;
        self.fractional_seconds = self.fractional_seconds.max(digits);
    }
}

/// The narrowest kind that fits both.
fn widen(current: ValueKind, next: ValueKind) -> ValueKind {
    use ValueKind::{BigInteger, Date, Decimal, Float, Integer, Text, Timestamp, TimestampTz};
    if current == next {
        return current;
    }
    let numeric = |kind| matches!(kind, Integer | BigInteger | Decimal | Float);
    if numeric(current) && numeric(next) {
        let rank = |kind| match kind {
            Integer => 0,
            BigInteger => 1,
            Decimal => 2,
            _ => 3,
        };
        return if rank(current) >= rank(next) {
            current
        } else {
            next
        };
    }
    match (current, next) {
        (Date, Timestamp) | (Timestamp, Date) => Timestamp,
        (Date | Timestamp, TimestampTz) | (TimestampTz, Date | Timestamp) => TimestampTz,
        _ => Text,
    }
}

fn integer_kind(value: i64) -> ValueKind {
    if i32::try_from(value).is_ok() {
        ValueKind::Integer
    } else {
        ValueKind::BigInteger
    }
}

/// `[+-]digits[.digits]` without a leading zero (`0` and `0.5` are fine): the integer and fraction digits.
fn split_number(text: &str) -> Option<(&str, Option<&str>)> {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (integer, fraction) = match unsigned.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (unsigned, None),
    };
    let all_digits =
        |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    if !all_digits(integer) || fraction.is_some_and(|fraction| !all_digits(fraction)) {
        return None;
    }
    if integer.len() > 1 && integer.starts_with('0') {
        return None;
    }
    Some((integer, fraction))
}

/// `1e5`, `-2.5E-3`: a number in scientific notation.
fn is_scientific(text: &str) -> bool {
    let Some((mantissa, exponent)) = text.split_once(['e', 'E']) else {
        return false;
    };
    let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
    split_number(mantissa).is_some()
        && !exponent.is_empty()
        && exponent.bytes().all(|byte| byte.is_ascii_digit())
}

/// `2026-10-21T10:00` or `2026-10-21 10:00`.
fn has_date_and_time(text: &str) -> bool {
    let (Some(date), Some(separator)) = (text.get(..10), text.as_bytes().get(10)) else {
        return false;
    };
    text.len() > 11 && matches!(separator, b'T' | b' ') && date.parse::<Date>().is_ok()
}

/// A `Z` or a `+hh:mm`/`-hh:mm` after the time. Only for text that `has_date_and_time`, whose first 11
/// bytes are ASCII.
fn has_offset(text: &str) -> bool {
    let time = &text[11..];
    time.ends_with(['Z', 'z']) || time.contains(['+', '-'])
}

fn digits(value: u64) -> u32 {
    value.checked_ilog10().map_or(1, |log| log + 1)
}

fn cell_text(cell: &Cell) -> Option<&str> {
    match cell {
        Cell::Text(text) => Some(text),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(values: &[&str]) -> ValueKind {
        let mut profile = ColumnProfile::default();
        for value in values {
            profile.observe(&Cell::Text((*value).into()));
        }
        profile.kind()
    }

    #[test]
    fn whole_numbers_are_integers_or_big_integers() {
        assert_eq!(kind_of(&["1", "-20", "+3"]), ValueKind::Integer);
        assert_eq!(kind_of(&["1", "3000000000"]), ValueKind::BigInteger);
        assert_eq!(kind_of(&["99999999999999999999"]), ValueKind::Decimal);
    }

    #[test]
    fn a_leading_zero_keeps_the_text() {
        assert_eq!(kind_of(&["007"]), ValueKind::Text);
        assert_eq!(kind_of(&["0", "0.5"]), ValueKind::Decimal);
    }

    #[test]
    fn fractions_are_decimals_with_their_digits() {
        let mut profile = ColumnProfile::default();
        for value in ["19.99", "1234.5", "7"] {
            profile.observe(&Cell::Text(value.into()));
        }

        assert_eq!(profile.kind(), ValueKind::Decimal);
        assert_eq!(profile.integer_digits, 4);
        assert_eq!(profile.scale, 2);
    }

    #[test]
    fn scientific_notation_is_a_float() {
        assert_eq!(kind_of(&["1e5", "2.5E-3", "4"]), ValueKind::Float);
    }

    #[test]
    fn booleans_dates_and_times() {
        assert_eq!(kind_of(&["true", "FALSE"]), ValueKind::Boolean);
        assert_eq!(kind_of(&["2026-10-21"]), ValueKind::Date);
        assert_eq!(kind_of(&["10:30", "23:59:59"]), ValueKind::Time);
        assert_eq!(
            kind_of(&["2026-10-21 10:30:00", "2026-10-21T11:00:00.250"]),
            ValueKind::Timestamp
        );
        assert_eq!(
            kind_of(&["2026-10-21T10:30:00Z", "2026-10-21T10:30:00-03:00"]),
            ValueKind::TimestampTz
        );
    }

    #[test]
    fn dates_widen_to_timestamps() {
        assert_eq!(
            kind_of(&["2026-10-21", "2026-10-21 10:00:00"]),
            ValueKind::Timestamp
        );
    }

    #[test]
    fn an_invalid_date_is_text() {
        assert_eq!(kind_of(&["2026-02-30"]), ValueKind::Text);
    }

    #[test]
    fn mixed_kinds_are_text() {
        assert_eq!(kind_of(&["1", "Ada"]), ValueKind::Text);
        assert_eq!(kind_of(&["true", "1"]), ValueKind::Text);
    }

    #[test]
    fn nulls_fit_anything_and_an_empty_column_is_text() {
        let mut profile = ColumnProfile::default();
        profile.observe(&Cell::Null);
        assert_eq!(profile.kind(), ValueKind::Text);

        profile.observe(&Cell::Int(5));
        profile.observe(&Cell::Null);
        assert_eq!(profile.kind(), ValueKind::Integer);
    }

    #[test]
    fn typed_cells_keep_their_kind() {
        let mut profile = ColumnProfile::default();
        profile.observe(&Cell::Bool(true));
        assert_eq!(profile.kind(), ValueKind::Boolean);

        let mut profile = ColumnProfile::default();
        profile.observe(&Cell::Int(1));
        profile.observe(&Cell::Float(1.5));
        assert_eq!(profile.kind(), ValueKind::Float);

        let mut profile = ColumnProfile::default();
        profile.observe(&Cell::Json("[1]".into()));
        assert_eq!(profile.kind(), ValueKind::Json);
    }

    #[test]
    fn tracks_the_longest_text_and_second_fractions() {
        let mut profile = ColumnProfile::default();
        profile.observe(&Cell::Text("año".into()));
        profile.observe(&Cell::Text("ab".into()));
        assert_eq!(profile.max_length, 3);

        let mut profile = ColumnProfile::default();
        profile.observe(&Cell::Text("2026-10-21 10:00:00.125".into()));
        assert_eq!(profile.fractional_seconds, 3);
    }
}
