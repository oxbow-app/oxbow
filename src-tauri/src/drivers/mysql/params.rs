//! Statement parameters for MySQL's binary protocol.
//!
//! Like PostgreSQL's driver, most values go as text and the server converts them to the column's type the way
//! it converts a quoted literal: `'2026-10-21'` binds to a `DATE`, a `DATETIME` or a `VARCHAR` alike, and a bad
//! value is the server's usual error. Text is not right for every variant, though, so each one is chosen for
//! what MySQL does with it:
//!
//! | Cell                                   | Sent as                     | Why                                     |
//! |----------------------------------------|-----------------------------|-----------------------------------------|
//! | `Null`                                 | `NULL`                      |                                         |
//! | `Bool`                                 | integer `0`/`1`             | MySQL has no boolean; `'true'` is `0`    |
//! | `Int`                                  | 64-bit integer              | MySQL compares a string with a number as doubles (it only converts the string exactly for some plain column comparisons), and doubles cannot tell ids above 2^53 apart |
//! | `Decimal` that is a whole number       | 64-bit (unsigned) integer   | same, for `BIGINT UNSIGNED` keys above `i64::MAX` |
//! | `Decimal` with a fraction              | text                        | converted exactly into `DECIMAL`        |
//! | `Float`                                | double                      | MySQL has no NaN or infinity: refused   |
//! | `Bytes`                                | the raw bytes               | never re-encoded as text                |
//! | `Text`, `Json`, `Uuid`, dates, times, `Other` | text (UTF-8)         | parsed by the server per column type    |
//! | `Array`                                | refused                     | MySQL has no array type                 |
//!
//! Dates, times and timestamps are text in the ISO 8601 forms Oxbow shows (`2026-10-21T01:56:09.500`,
//! `…+00:00`), which MySQL 8 parses (the offset since 8.0.19). MariaDB refuses a timestamp with an offset, so
//! there a `TimestampTz` is sent as its reading in the session zone, which is what MySQL converts it to.

use mysql_async::{Params, Value};

use crate::domain::{Cell, DriverError};
use crate::drivers::session_zone::SessionZone;

/// How a timestamp with an offset is sent.
#[derive(Debug, Clone, Copy)]
pub(super) enum ZonedTimestamps<'a> {
    /// As written: the server reads the offset (MySQL).
    WithOffset,
    /// As the reading in the session zone: the server takes no offset (MariaDB).
    InSessionZone(&'a SessionZone),
}

/// The parameters for `exec_iter`, in placeholder order.
pub(super) fn to_params(cells: &[Cell], zoned: ZonedTimestamps) -> Result<Params, DriverError> {
    if cells.is_empty() {
        return Ok(Params::Empty);
    }
    let values = cells
        .iter()
        .enumerate()
        .map(|(index, cell)| to_value(cell, zoned).map_err(|reason| invalid_param(index, reason)))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Params::Positional(values))
}

fn to_value(cell: &Cell, zoned: ZonedTimestamps) -> Result<Value, &'static str> {
    if let (Cell::TimestampTz(text), ZonedTimestamps::InSessionZone(zone)) = (cell, zoned) {
        // A text the zone cannot convert goes as written, for the server's own error.
        let reading = zone.local_reading(text).unwrap_or_else(|| text.clone());
        return Ok(Value::Bytes(reading.into_bytes()));
    }
    let value = match cell {
        Cell::Null => Value::NULL,
        Cell::Bool(value) => Value::Int(i64::from(*value)),
        Cell::Int(value) => Value::Int(*value),
        Cell::Float(value) if value.is_finite() => Value::Double(*value),
        Cell::Float(_) => return Err("MySQL cannot store NaN or infinity"),
        Cell::Decimal(text) => decimal_value(text),
        Cell::Bytes(bytes) => Value::Bytes(bytes.clone()),
        Cell::Array(_) => return Err("MySQL has no array type"),
        Cell::Text(text)
        | Cell::Json(text)
        | Cell::Uuid(text)
        | Cell::Date(text)
        | Cell::Time(text)
        | Cell::Timestamp(text)
        | Cell::TimestampTz(text)
        | Cell::Other { text, .. } => Value::Bytes(text.as_bytes().to_vec()),
    };
    Ok(value)
}

/// A whole number as an integer (so comparisons with integer columns stay exact), anything else as text.
fn decimal_value(text: &str) -> Value {
    if let Ok(number) = text.parse::<i64>() {
        return Value::Int(number);
    }
    if let Ok(number) = text.parse::<u64>() {
        return Value::UInt(number);
    }
    Value::Bytes(text.as_bytes().to_vec())
}

fn invalid_param(index: usize, reason: &str) -> DriverError {
    DriverError::Query {
        message: format!("parameter {} cannot be sent: {reason}", index + 1),
        code: None,
    }
}

#[cfg(test)]
mod tests {
    use mysql_async::{Params, Value};

    use super::{ZonedTimestamps, to_params, to_value};
    use crate::domain::{Cell, DriverError};
    use crate::drivers::session_zone::SessionZone;

    const MYSQL: ZonedTimestamps = ZonedTimestamps::WithOffset;

    fn bytes(text: &str) -> Value {
        Value::Bytes(text.as_bytes().to_vec())
    }

    #[test]
    fn no_cells_are_no_params() {
        assert_eq!(to_params(&[], MYSQL), Ok(Params::Empty));
    }

    #[test]
    fn cells_bind_in_order() {
        assert_eq!(
            to_params(&[Cell::Int(1), Cell::Null], MYSQL),
            Ok(Params::Positional(vec![Value::Int(1), Value::NULL]))
        );
    }

    #[test]
    fn each_variant_uses_the_value_mysql_handles_correctly() {
        let cases = [
            (Cell::Null, Value::NULL),
            (Cell::Bool(true), Value::Int(1)),
            (Cell::Bool(false), Value::Int(0)),
            (
                Cell::Int(9_007_199_254_740_993),
                Value::Int(9_007_199_254_740_993),
            ),
            (Cell::Float(0.1), Value::Double(0.1)),
            (
                Cell::Bytes(vec![0x00, 0xff]),
                Value::Bytes(vec![0x00, 0xff]),
            ),
            (Cell::Text("it's".into()), bytes("it's")),
            (Cell::Json(r#"{"a": 1}"#.into()), bytes(r#"{"a": 1}"#)),
            (Cell::Date("2026-10-21".into()), bytes("2026-10-21")),
            (Cell::Time("-838:59:59".into()), bytes("-838:59:59")),
            (
                Cell::Timestamp("2026-10-21T01:56:09.500".into()),
                bytes("2026-10-21T01:56:09.500"),
            ),
            (
                Cell::TimestampTz("2026-10-21T04:56:09+00:00".into()),
                bytes("2026-10-21T04:56:09+00:00"),
            ),
            (
                Cell::Other {
                    type_name: "geometry".into(),
                    text: "POINT(1 2)".into(),
                },
                bytes("POINT(1 2)"),
            ),
        ];
        for (cell, expected) in cases {
            assert_eq!(to_value(&cell, MYSQL), Ok(expected), "{cell:?}");
        }
    }

    #[test]
    fn whole_decimals_are_integers_so_big_keys_compare_exactly() {
        assert_eq!(
            to_value(&Cell::Decimal("-42".into()), MYSQL),
            Ok(Value::Int(-42))
        );
        assert_eq!(
            to_value(&Cell::Decimal("18446744073709551615".into()), MYSQL),
            Ok(Value::UInt(u64::MAX))
        );
    }

    #[test]
    fn decimals_with_a_fraction_or_too_big_for_u64_are_text() {
        assert_eq!(
            to_value(&Cell::Decimal("12345678901234567890.123".into()), MYSQL),
            Ok(bytes("12345678901234567890.123"))
        );
        assert_eq!(
            to_value(&Cell::Decimal("18446744073709551616".into()), MYSQL),
            Ok(bytes("18446744073709551616"))
        );
    }

    #[test]
    fn non_finite_floats_are_refused_with_the_parameter_position() {
        let result = to_params(&[Cell::Int(1), Cell::Float(f64::NAN)], MYSQL);

        assert!(
            matches!(&result, Err(DriverError::Query { message, code: None }) if message.starts_with("parameter 2 ")),
            "{result:?}"
        );
    }

    #[test]
    fn arrays_are_refused() {
        assert!(to_value(&Cell::Array(vec![Cell::Int(1)]), MYSQL).is_err());
    }

    #[test]
    fn without_offset_support_a_zoned_timestamp_is_the_session_zone_reading() {
        let zone = SessionZone::parse("-03:00");
        let mariadb = ZonedTimestamps::InSessionZone(&zone);

        assert_eq!(
            to_value(
                &Cell::TimestampTz("2026-10-21T04:56:09.500+00:00".into()),
                mariadb
            ),
            Ok(bytes("2026-10-21T01:56:09.5"))
        );
        assert_eq!(
            to_value(&Cell::Timestamp("2026-10-21T01:56:09".into()), mariadb),
            Ok(bytes("2026-10-21T01:56:09"))
        );
    }
}
