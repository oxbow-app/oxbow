//! A [`Cell`] as a JSON value, shared by JSON and JSON Lines.
//!
//! - NULL is `null`, booleans are booleans.
//! - Integers are numbers when JavaScript represents them exactly (within ±(2^53 − 1)) and strings of their
//!   digits otherwise, like the IPC wire format, so no reader rounds them.
//! - Finite floats are numbers; `NaN` and the infinities, which JSON has no number for, are strings.
//! - Decimals are strings unless `decimals_as_numbers` (then `NaN`/`Infinity` decimals stay strings).
//! - JSON cells are embedded as JSON exactly as the server sent them (big numbers and key order survive);
//!   text that does not parse as JSON is written as a string instead.
//! - Bytes are lowercase hex strings, the same encoding as the wire and the grid.
//! - Dates, times and timestamps are their ISO 8601 text; UUIDs and unmapped types their text.
//! - Arrays are JSON arrays of the same rules.

use std::fmt::Write as _;

use serde::de::IgnoredAny;

use crate::domain::Cell;

use super::value::{float_text, hex, is_plain_number};

/// The largest integer JavaScript represents exactly (`Number.MAX_SAFE_INTEGER`).
const MAX_SAFE_INTEGER: i64 = (1 << 53) - 1;

/// Appends `cell` as JSON to `out`.
pub fn push_json_value(out: &mut String, cell: &Cell, decimals_as_numbers: bool) {
    match cell {
        Cell::Null => out.push_str("null"),
        Cell::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Cell::Int(value) if (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(value) => {
            // Writing to a String cannot fail.
            let _ = write!(out, "{value}");
        }
        Cell::Int(value) => push_json_string(out, &value.to_string()),
        Cell::Float(value) if value.is_finite() => out.push_str(&float_text(*value)),
        Cell::Float(value) => push_json_string(out, &float_text(*value)),
        Cell::Decimal(text) if decimals_as_numbers && is_json_number(text) => out.push_str(text),
        Cell::Json(text) if is_valid_json(text) => out.push_str(text.trim()),
        Cell::Bytes(bytes) => push_json_string(out, &hex(bytes)),
        Cell::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                push_json_value(out, item, decimals_as_numbers);
            }
            out.push(']');
        }
        Cell::Other { text, .. } => push_json_string(out, text),
        Cell::Decimal(text)
        | Cell::Json(text)
        | Cell::Text(text)
        | Cell::Uuid(text)
        | Cell::Date(text)
        | Cell::Time(text)
        | Cell::Timestamp(text)
        | Cell::TimestampTz(text) => push_json_string(out, text),
    }
}

/// Appends `text` as a quoted, escaped JSON string.
pub fn push_json_string(out: &mut String, text: &str) {
    // Serializing a &str to a String cannot fail.
    out.push_str(&serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_owned()));
}

/// A decimal written bare must also be valid JSON: no leading `+`, no leading `.`.
fn is_json_number(text: &str) -> bool {
    is_plain_number(text) && serde_json::from_str::<IgnoredAny>(text).is_ok()
}

/// Checked without building a value, so big numbers are not parsed into floats.
fn is_valid_json(text: &str) -> bool {
    serde_json::from_str::<IgnoredAny>(text).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(cell: &Cell) -> String {
        let mut out = String::new();
        push_json_value(&mut out, cell, false);
        out
    }

    #[test]
    fn safe_integers_are_numbers_and_bigger_ones_strings() {
        assert_eq!(json(&Cell::Int(9_007_199_254_740_991)), "9007199254740991");
        assert_eq!(
            json(&Cell::Int(9_007_199_254_740_992)),
            "\"9007199254740992\""
        );
        assert_eq!(json(&Cell::Int(i64::MIN)), "\"-9223372036854775808\"");
    }

    #[test]
    fn non_finite_floats_are_strings() {
        assert_eq!(json(&Cell::Float(f64::INFINITY)), "\"Infinity\"");
        assert_eq!(json(&Cell::Float(1.5)), "1.5");
    }

    #[test]
    fn decimals_are_strings_unless_asked_and_nan_stays_a_string() {
        let decimal = Cell::Decimal("-12.50".into());
        let mut as_number = String::new();
        push_json_value(&mut as_number, &decimal, true);
        let mut nan = String::new();
        push_json_value(&mut nan, &Cell::Decimal("NaN".into()), true);

        assert_eq!(json(&decimal), "\"-12.50\"");
        assert_eq!(as_number, "-12.50");
        assert_eq!(nan, "\"NaN\"");
    }

    #[test]
    fn json_cells_are_embedded_with_every_digit() {
        let text = r#"{"b":1,"a":12345678901234567890123}"#;

        assert_eq!(json(&Cell::Json(text.into())), text);
    }

    #[test]
    fn invalid_json_text_becomes_a_string() {
        assert_eq!(json(&Cell::Json("{oops".into())), "\"{oops\"");
    }

    #[test]
    fn bytes_are_hex_strings_and_arrays_nest() {
        assert_eq!(json(&Cell::Bytes(vec![0xde, 0xad])), "\"dead\"");
        assert_eq!(
            json(&Cell::Array(vec![
                Cell::Int(1),
                Cell::Null,
                Cell::Text("x".into())
            ])),
            "[1,null,\"x\"]"
        );
    }

    #[test]
    fn strings_are_escaped() {
        assert_eq!(
            json(&Cell::Text("say \"hi\"\n\u{1}".into())),
            "\"say \\\"hi\\\"\\n\\u0001\""
        );
    }
}
