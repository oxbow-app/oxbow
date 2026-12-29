//! Statement parameters, sent in PostgreSQL's text format.
//!
//! The server parses each value with the input function of the placeholder's type, exactly as it parses a
//! quoted literal, so a `Cell` that came out of the grid as `Cell::Date("2026-10-21")` binds to a `date`, a
//! `timestamptz` or a `text` placeholder alike, and a bad value is the server's usual error
//! (`invalid input syntax for type date`). Binary encoding would need an encoder per type and per variant.

use std::error::Error;
use std::fmt::Write as _;

use bytes::{BufMut, BytesMut};
use tokio_postgres::types::{Format, IsNull, ToSql, Type, to_sql_checked};

use crate::domain::Cell;

/// One parameter, borrowed from the caller's cells.
#[derive(Debug)]
pub(super) struct TextParam<'a>(pub(super) &'a Cell);

impl ToSql for TextParam<'_> {
    fn to_sql(
        &self,
        _ty: &Type,
        out: &mut BytesMut,
    ) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
        let Some(text) = text_of(self.0) else {
            return Ok(IsNull::Yes);
        };
        out.put_slice(text.as_bytes());
        Ok(IsNull::No)
    }

    /// Any type: the server decides whether the text is valid for it.
    fn accepts(_ty: &Type) -> bool {
        true
    }

    fn encode_format(&self, _ty: &Type) -> Format {
        Format::Text
    }

    to_sql_checked!();
}

/// The text PostgreSQL's input functions accept for `cell`, or `None` for SQL NULL.
fn text_of(cell: &Cell) -> Option<String> {
    let text = match cell {
        Cell::Null => return None,
        Cell::Bool(value) => value.to_string(),
        Cell::Int(value) => value.to_string(),
        Cell::Float(value) => float_text(*value),
        Cell::Bytes(bytes) => bytea_text(bytes),
        Cell::Array(elements) => array_text(elements),
        Cell::Decimal(text)
        | Cell::Text(text)
        | Cell::Json(text)
        | Cell::Uuid(text)
        | Cell::Date(text)
        | Cell::Time(text)
        | Cell::Timestamp(text)
        | Cell::TimestampTz(text)
        | Cell::Other { text, .. } => text.clone(),
    };
    Some(text)
}

/// Rust prints the shortest text that reads back as the same `f64`; only the non-finite values need the
/// spelling PostgreSQL uses.
fn float_text(value: f64) -> String {
    match value {
        value if value.is_nan() => "NaN".into(),
        f64::INFINITY => "Infinity".into(),
        f64::NEG_INFINITY => "-Infinity".into(),
        value => value.to_string(),
    }
}

/// The hex format: `\x` followed by two digits per byte.
fn bytea_text(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(2 + bytes.len() * 2);
    text.push_str("\\x");
    for byte in bytes {
        // Writing to a String cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// An array literal: `{1,NULL,"a \"b\""}`. Every element except NULL and nested arrays is quoted, so commas,
/// braces and spaces inside values need no special cases.
fn array_text(elements: &[Cell]) -> String {
    let mut text = String::from("{");
    for (index, element) in elements.iter().enumerate() {
        if index > 0 {
            text.push(',');
        }
        match element {
            Cell::Array(nested) => text.push_str(&array_text(nested)),
            element => match text_of(element) {
                None => text.push_str("NULL"),
                Some(value) => push_quoted(&mut text, &value),
            },
        }
    }
    text.push('}');
    text
}

fn push_quoted(text: &mut String, value: &str) {
    text.push('"');
    for character in value.chars() {
        if matches!(character, '"' | '\\') {
            text.push('\\');
        }
        text.push(character);
    }
    text.push('"');
}

#[cfg(test)]
mod tests {
    use bytes::BytesMut;
    use tokio_postgres::types::{Format, IsNull, ToSql, Type};

    use super::{TextParam, text_of};
    use crate::domain::Cell;

    #[test]
    fn scalars_use_the_text_postgres_parses() {
        let cases = [
            (Cell::Bool(true), "true"),
            (Cell::Int(-9_007_199_254_740_993), "-9007199254740993"),
            (Cell::Float(1.5), "1.5"),
            (Cell::Float(0.1), "0.1"),
            (Cell::Float(f64::NAN), "NaN"),
            (Cell::Float(f64::INFINITY), "Infinity"),
            (Cell::Float(f64::NEG_INFINITY), "-Infinity"),
            (
                Cell::Decimal("12345678901234567890.123".into()),
                "12345678901234567890.123",
            ),
            (Cell::Text("it's".into()), "it's"),
            (Cell::Json(r#"{"a": 1.000}"#.into()), r#"{"a": 1.000}"#),
            (Cell::Bytes(vec![0x00, 0xff, 0x10]), "\\x00ff10"),
            (Cell::Bytes(Vec::new()), "\\x"),
            (
                Cell::TimestampTz("2026-10-21T04:56:09+00:00".into()),
                "2026-10-21T04:56:09+00:00",
            ),
            (
                Cell::Other {
                    type_name: "inet".into(),
                    text: "10.0.0.1".into(),
                },
                "10.0.0.1",
            ),
        ];
        for (cell, expected) in cases {
            assert_eq!(text_of(&cell).as_deref(), Some(expected), "{cell:?}");
        }
    }

    #[test]
    fn null_is_sql_null() {
        assert_eq!(text_of(&Cell::Null), None);
    }

    #[test]
    fn arrays_quote_elements_and_keep_null_and_nesting() {
        let array = Cell::Array(vec![
            Cell::Int(1),
            Cell::Null,
            Cell::Text(r#"a "b", {c}\d"#.into()),
            Cell::Array(vec![Cell::Bool(false)]),
        ]);

        assert_eq!(
            text_of(&array).as_deref(),
            Some(r#"{"1",NULL,"a \"b\", {c}\\d",{"false"}}"#)
        );
        assert_eq!(text_of(&Cell::Array(Vec::new())).as_deref(), Some("{}"));
    }

    #[test]
    fn encodes_as_text_for_any_type() {
        let param = TextParam(&Cell::Date("2026-10-21".into()));
        let mut out = BytesMut::new();

        let is_null = param.to_sql(&Type::DATE, &mut out).expect("encodes");

        assert!(matches!(is_null, IsNull::No));
        assert_eq!(&out[..], b"2026-10-21");
        assert!(matches!(param.encode_format(&Type::DATE), Format::Text));
        assert!(<TextParam<'_> as ToSql>::accepts(&Type::JSONB));
    }

    #[test]
    fn null_encodes_no_bytes() {
        let mut out = BytesMut::new();

        let is_null = TextParam(&Cell::Null)
            .to_sql(&Type::INT8, &mut out)
            .expect("encodes");

        assert!(matches!(is_null, IsNull::Yes));
        assert!(out.is_empty());
    }
}
