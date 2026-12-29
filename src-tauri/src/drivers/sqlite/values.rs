use rusqlite::types::{Value, ValueRef};

use crate::domain::Cell;

/// What a column's declared type says about its values, which SQLite itself only stores by affinity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Declared {
    Plain,
    Boolean,
    Decimal,
    Json,
    Uuid,
    Date,
    Time,
    Timestamp,
}

impl Declared {
    pub(super) fn of(decl_type: Option<&str>) -> Self {
        let Some(decl_type) = decl_type else {
            return Self::Plain;
        };
        let lower = decl_type.to_ascii_lowercase();
        match lower.split('(').next().unwrap_or_default().trim() {
            "bool" | "boolean" => Self::Boolean,
            "decimal" | "numeric" => Self::Decimal,
            "json" | "jsonb" => Self::Json,
            "uuid" => Self::Uuid,
            "date" => Self::Date,
            "time" => Self::Time,
            "datetime" | "timestamp" => Self::Timestamp,
            _ => Self::Plain,
        }
    }
}

/// The cell for a stored value. SQLite lets any column hold any value, so the declared type only applies to
/// values that fit it: `'abc'` in a `date` column stays text.
pub(super) fn decode(value: ValueRef<'_>, declared: Declared) -> Cell {
    match value {
        ValueRef::Null => Cell::Null,
        ValueRef::Integer(number) => match (declared, number) {
            (Declared::Boolean, 0) => Cell::Bool(false),
            (Declared::Boolean, 1) => Cell::Bool(true),
            _ => Cell::Int(number),
        },
        ValueRef::Real(number) => Cell::Float(number),
        ValueRef::Text(bytes) => decode_text(String::from_utf8_lossy(bytes).into_owned(), declared),
        ValueRef::Blob(bytes) => Cell::Bytes(bytes.to_vec()),
    }
}

fn decode_text(text: String, declared: Declared) -> Cell {
    let digit_at_start = text.starts_with(|c: char| c.is_ascii_digit());
    match declared {
        Declared::Decimal if digit_at_start || text.starts_with(['-', '+', '.']) => {
            Cell::Decimal(text)
        }
        Declared::Json => Cell::Json(text),
        Declared::Uuid => Cell::Uuid(text),
        Declared::Date if digit_at_start => Cell::Date(text),
        Declared::Time if digit_at_start => Cell::Time(text),
        Declared::Timestamp if digit_at_start => Cell::Timestamp(text),
        _ => Cell::Text(text),
    }
}

/// The value a cell binds as. Unlike the server engines, SQLite does not parse a parameter into the column's
/// type outside of its affinity rules, so numbers and blobs keep their own storage class.
pub(super) fn encode(cell: &Cell) -> Value {
    match cell {
        Cell::Null => Value::Null,
        Cell::Bool(value) => Value::Integer(i64::from(*value)),
        Cell::Int(value) => Value::Integer(*value),
        Cell::Float(value) => Value::Real(*value),
        Cell::Bytes(bytes) => Value::Blob(bytes.clone()),
        Cell::Decimal(text)
        | Cell::Text(text)
        | Cell::Json(text)
        | Cell::Uuid(text)
        | Cell::Date(text)
        | Cell::Time(text)
        | Cell::Timestamp(text)
        | Cell::TimestampTz(text)
        | Cell::Other { text, .. } => Value::Text(text.clone()),
        Cell::Array(_) => Value::Text(serde_json::to_string(cell).unwrap_or_default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_boolean_column_reads_zero_and_one_as_booleans_and_keeps_other_numbers() {
        let declared = Declared::of(Some("BOOLEAN"));

        assert_eq!(decode(ValueRef::Integer(1), declared), Cell::Bool(true));
        assert_eq!(decode(ValueRef::Integer(7), declared), Cell::Int(7));
    }

    #[test]
    fn text_that_does_not_fit_the_declared_type_stays_text() {
        let declared = Declared::of(Some("date"));

        assert_eq!(
            decode(ValueRef::Text(b"2026-11-01"), declared),
            Cell::Date("2026-11-01".into())
        );
        assert_eq!(
            decode(ValueRef::Text(b"soon"), declared),
            Cell::Text("soon".into())
        );
    }

    #[test]
    fn a_declared_length_does_not_hide_the_type() {
        assert_eq!(Declared::of(Some("DECIMAL(10,2)")), Declared::Decimal);
        assert_eq!(Declared::of(Some("varchar(40)")), Declared::Plain);
        assert_eq!(Declared::of(None), Declared::Plain);
    }

    #[test]
    fn numbers_and_blobs_bind_with_their_own_storage_class() {
        assert_eq!(encode(&Cell::Bool(true)), Value::Integer(1));
        assert_eq!(encode(&Cell::Int(5)), Value::Integer(5));
        assert_eq!(encode(&Cell::Bytes(vec![1])), Value::Blob(vec![1]));
        assert_eq!(
            encode(&Cell::Date("2026-11-01".into())),
            Value::Text("2026-11-01".into())
        );
    }
}
