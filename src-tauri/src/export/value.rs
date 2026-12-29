//! How a [`Cell`] reads as text, shared by the text formats. It mirrors the grid's copy
//! (`src/app/features/results/cells/format/cell-to-text.ts`): bytes as lowercase hex, arrays in PostgreSQL's literal
//! style (`{1,2,NULL}`), dates and times as the engine's ISO text, JSON as the server's text.

use std::borrow::Cow;
use std::fmt::Write as _;

use crate::domain::Cell;

/// The full text of a value, or `None` for SQL NULL so each format spells NULL its own way.
pub fn cell_text(cell: &Cell) -> Option<Cow<'_, str>> {
    let text = match cell {
        Cell::Null => return None,
        Cell::Bool(value) => Cow::Borrowed(if *value { "true" } else { "false" }),
        Cell::Int(value) => Cow::Owned(value.to_string()),
        Cell::Float(value) => Cow::Owned(float_text(*value)),
        Cell::Bytes(bytes) => Cow::Owned(hex(bytes)),
        Cell::Array(items) => Cow::Owned(array_text(items)),
        Cell::Other { text, .. } => Cow::Borrowed(text.as_str()),
        Cell::Decimal(text)
        | Cell::Text(text)
        | Cell::Json(text)
        | Cell::Uuid(text)
        | Cell::Date(text)
        | Cell::Time(text)
        | Cell::Timestamp(text)
        | Cell::TimestampTz(text) => Cow::Borrowed(text.as_str()),
    };
    Some(text)
}

/// The cell's text, with NULL spelled `null_text`.
pub fn cell_text_or<'a>(cell: &'a Cell, null_text: &'a str) -> Cow<'a, str> {
    cell_text(cell).unwrap_or(Cow::Borrowed(null_text))
}

/// The shortest text that parses back to the same `f64` (`0.1`, `1e+21`, as JavaScript writes them), and
/// `NaN`, `Infinity` and `-Infinity` for the values JSON has no number for.
pub fn float_text(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value.is_sign_positive() {
            "Infinity".to_owned()
        } else {
            "-Infinity".to_owned()
        };
    }
    // serde_json prints finite floats with the shortest round-trip representation.
    serde_json::to_string(&value).unwrap_or_else(|_| value.to_string())
}

/// Lowercase hex, two digits per byte, no prefix (the wire format of `Cell::Bytes`).
pub fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing to a String cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// An array in PostgreSQL's literal style; elements with spaces, commas, braces, quotes or backslashes are
/// quoted, nested arrays are not.
pub fn array_text(items: &[Cell]) -> String {
    let parts: Vec<String> = items
        .iter()
        .map(|item| {
            let Some(text) = cell_text(item) else {
                return "NULL".to_owned();
            };
            let plain = !text
                .chars()
                .any(|c| c.is_whitespace() || matches!(c, ',' | '{' | '}' | '"' | '\\'));
            if matches!(item, Cell::Array(_)) || (plain && !text.is_empty()) {
                return text.into_owned();
            }
            format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
        })
        .collect();
    format!("{{{}}}", parts.join(","))
}

/// Whether a decimal's text is a plain number (`-12.50`, `1e5`), as opposed to `NaN` or `Infinity`, which
/// PostgreSQL's `numeric` also allows.
pub fn is_plain_number(text: &str) -> bool {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    digits.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        && digits.chars().any(|c| c.is_ascii_digit())
        && digits
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '-' | '+'))
}

/// Column names made unique for formats keyed by name (JSON objects): a repeated name gets `_2`, `_3`, ...
/// (`select 1 as a, 2 as a` has two columns called `a`).
pub fn unique_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut unique: Vec<String> = Vec::new();
    for name in names {
        let mut candidate = name.to_owned();
        let mut suffix = 2;
        while unique.contains(&candidate) {
            candidate = format!("{name}_{suffix}");
            suffix += 1;
        }
        unique.push(candidate);
    }
    unique
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_has_no_text() {
        assert_eq!(cell_text(&Cell::Null), None);
    }

    #[test]
    fn floats_use_the_shortest_round_trip_text() {
        assert_eq!(float_text(0.1), "0.1");
        assert_eq!(float_text(1e21), "1e+21");
        assert_eq!(float_text(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(float_text(f64::NAN), "NaN");
    }

    #[test]
    fn bytes_are_lowercase_hex() {
        assert_eq!(hex(&[0x00, 0xab, 0xff]), "00abff");
    }

    #[test]
    fn arrays_quote_elements_that_need_it_and_spell_null() {
        let cell = Cell::Array(vec![
            Cell::Int(1),
            Cell::Null,
            Cell::Text("a b".into()),
            Cell::Text("say \"hi\"".into()),
            Cell::Text(String::new()),
            Cell::Array(vec![Cell::Int(2)]),
        ]);

        assert_eq!(
            cell_text(&cell).unwrap(),
            r#"{1,NULL,"a b","say \"hi\"","",{2}}"#
        );
    }

    #[test]
    fn plain_numbers_are_told_from_nan_and_infinity() {
        assert!(is_plain_number("-12.50"));
        assert!(is_plain_number("1e5"));
        assert!(is_plain_number(".5"));
        assert!(!is_plain_number("NaN"));
        assert!(!is_plain_number("Infinity"));
        assert!(!is_plain_number("-"));
    }

    #[test]
    fn repeated_names_get_a_suffix() {
        assert_eq!(unique_names(["a", "b", "a", "a"]), ["a", "b", "a_2", "a_3"]);
    }
}
