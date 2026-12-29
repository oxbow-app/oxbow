use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// One value of a result set, converted from the engine's native type.
///
/// Drivers map every SQL type to exactly one variant, and the same SQL type maps to the same variant on
/// every engine. Values that have no faithful Rust representation (decimals, dates, timestamps) are kept as
/// the engine's canonical text so nothing is lost to rounding or time zone conversion.
///
/// `Deserialize` accepts exactly what `Serialize` writes, so a cell sent to the frontend comes back
/// unchanged (as a statement parameter or in a grid edit).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum Cell {
    Null,
    Bool(bool),
    /// Integer. Serialized as a JSON number when it is a JavaScript safe integer (within ±(2^53 − 1)),
    /// and as a JSON string of its decimal digits otherwise, so the frontend never sees a rounded value
    /// and can tell the two cases apart by the JSON type.
    #[serde(serialize_with = "serialize_int")]
    Int(i64),
    /// Floating point. Finite values are JSON numbers; `NaN`, `Infinity` and `-Infinity`, which JSON has
    /// no number for, are serialized as the strings `"NaN"`, `"Infinity"` and `"-Infinity"`.
    #[serde(serialize_with = "serialize_float")]
    Float(f64),
    /// Exact numeric (`numeric`, `decimal`) as canonical text.
    Decimal(String),
    Text(String),
    #[serde(serialize_with = "serialize_hex")]
    Bytes(Vec<u8>),
    /// `json`/`jsonb` exactly as the server sent it, serialized as a JSON string. It is never parsed, so
    /// big numbers keep every digit and key order and duplicate keys stay as the server returned them.
    Json(String),
    Uuid(String),
    /// ISO 8601 date, `2026-10-21`.
    Date(String),
    /// ISO 8601 time, with offset when the type has one.
    Time(String),
    /// Timestamp without time zone, ISO 8601.
    Timestamp(String),
    /// Timestamp with time zone, ISO 8601 with offset.
    TimestampTz(String),
    Array(Vec<Cell>),
    /// A type Oxbow does not map yet, shown as the engine's text representation.
    #[serde(rename_all = "camelCase")]
    Other {
        type_name: String,
        text: String,
    },
}

/// The largest integer JavaScript represents exactly (`Number.MAX_SAFE_INTEGER`, 2^53 − 1).
const MAX_SAFE_INTEGER: i64 = (1 << 53) - 1;

fn serialize_int<S: Serializer>(value: &i64, serializer: S) -> Result<S::Ok, S::Error> {
    if (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(value) {
        return serializer.serialize_i64(*value);
    }
    serializer.collect_str(value)
}

fn serialize_float<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    if value.is_finite() {
        return serializer.serialize_f64(*value);
    }
    let text = if value.is_nan() {
        "NaN"
    } else if value.is_sign_positive() {
        "Infinity"
    } else {
        "-Infinity"
    };
    serializer.serialize_str(text)
}

fn serialize_hex<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    serializer.serialize_str(&hex)
}

/// The wire shape of a [`Cell`], before the encoded values (big integers, non-finite floats, hex bytes)
/// are decoded.
#[derive(Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
enum WireCell {
    Null,
    Bool(bool),
    Int(WireInt),
    Float(WireFloat),
    Decimal(String),
    Text(String),
    Bytes(String),
    Json(String),
    Uuid(String),
    Date(String),
    Time(String),
    Timestamp(String),
    TimestampTz(String),
    Array(Vec<Cell>),
    #[serde(rename_all = "camelCase")]
    Other {
        type_name: String,
        text: String,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum WireInt {
    Number(i64),
    Digits(String),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum WireFloat {
    Number(f64),
    NonFinite(String),
}

impl<'de> Deserialize<'de> for Cell {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;

        let cell =
            match WireCell::deserialize(deserializer)? {
                WireCell::Null => Cell::Null,
                WireCell::Bool(value) => Cell::Bool(value),
                WireCell::Int(WireInt::Number(value)) => Cell::Int(value),
                WireCell::Int(WireInt::Digits(digits)) => Cell::Int(
                    digits
                        .parse()
                        .map_err(|_| D::Error::custom("an int value must be a 64-bit integer"))?,
                ),
                WireCell::Float(WireFloat::Number(value)) => Cell::Float(value),
                WireCell::Float(WireFloat::NonFinite(text)) => {
                    Cell::Float(parse_non_finite(&text).ok_or_else(|| {
                        D::Error::custom("a float string must be NaN, Infinity or -Infinity")
                    })?)
                }
                WireCell::Decimal(text) => Cell::Decimal(text),
                WireCell::Text(text) => Cell::Text(text),
                WireCell::Bytes(hex) => Cell::Bytes(decode_hex(&hex).ok_or_else(|| {
                    D::Error::custom("bytes must be an even number of hex digits")
                })?),
                WireCell::Json(text) => Cell::Json(text),
                WireCell::Uuid(text) => Cell::Uuid(text),
                WireCell::Date(text) => Cell::Date(text),
                WireCell::Time(text) => Cell::Time(text),
                WireCell::Timestamp(text) => Cell::Timestamp(text),
                WireCell::TimestampTz(text) => Cell::TimestampTz(text),
                WireCell::Array(cells) => Cell::Array(cells),
                WireCell::Other { type_name, text } => Cell::Other { type_name, text },
            };
        Ok(cell)
    }
}

fn parse_non_finite(text: &str) -> Option<f64> {
    match text {
        "NaN" => Some(f64::NAN),
        "Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ => None,
    }
}

fn decode_hex(hex: &str) -> Option<Vec<u8>> {
    let (pairs, odd_digit) = hex.as_bytes().as_chunks::<2>();
    if !odd_digit.is_empty() {
        return None;
    }
    pairs
        .iter()
        .map(|&[high, low]| {
            let high = char::from(high).to_digit(16)?;
            let low = char::from(low).to_digit(16)?;
            u8::try_from(high * 16 + low).ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Cell;
    use serde_json::json;

    #[test]
    fn serializes_other_with_camel_case_fields() {
        let value = serde_json::to_value(Cell::Other {
            type_name: "tsvector".into(),
            text: "'a':1".into(),
        })
        .expect("Cell serializes");

        assert_eq!(
            value,
            json!({ "type": "other", "value": { "typeName": "tsvector", "text": "'a':1" } })
        );
    }

    /// Equality that treats two NaNs as equal and tells `0.0` from `-0.0`, so a round trip is checked
    /// bit for bit.
    fn same(left: &Cell, right: &Cell) -> bool {
        match (left, right) {
            (Cell::Float(a), Cell::Float(b)) => {
                a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
            }
            (Cell::Array(a), Cell::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y))
            }
            _ => left == right,
        }
    }

    /// One cell of every variant, with the edge values of each encoding.
    fn samples() -> Vec<Cell> {
        let safe = (1_i64 << 53) - 1;
        let ints = [
            0,
            1,
            -1,
            42,
            safe,
            -safe,
            safe + 1,
            -safe - 1,
            i64::MAX,
            i64::MIN,
        ];
        let floats = [
            0.0,
            -0.0,
            1.5,
            0.1,
            -2.75e-300,
            f64::MIN_POSITIVE,
            5e-324,
            f64::MAX,
            f64::MIN,
            f64::EPSILON,
            1e21,
            9_007_199_254_740_992.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        let mut cells = vec![Cell::Null, Cell::Bool(true), Cell::Bool(false)];
        cells.extend(ints.into_iter().map(Cell::Int));
        cells.extend(floats.into_iter().map(Cell::Float));
        cells.extend([
            Cell::Decimal("-12345678901234567890.000000001".into()),
            Cell::Text(String::new()),
            Cell::Text("ñandú 🦀 \"quoted\" \\ \n line".into()),
            Cell::Bytes(Vec::new()),
            Cell::Bytes((0..=255).collect()),
            Cell::Json(r#"{"b":1,"a":12345678901234567890123}"#.into()),
            Cell::Uuid("6f1c1a4e-5b8e-4f0a-9c3d-2a1b0c9d8e7f".into()),
            Cell::Date("2026-10-21".into()),
            Cell::Time("23:59:59.999999+05:30".into()),
            Cell::Timestamp("2026-10-21T01:56:09.123456".into()),
            Cell::TimestampTz("2026-10-21T01:56:09-03:00".into()),
            Cell::Array(Vec::new()),
            Cell::Array(vec![
                Cell::Int(i64::MAX),
                Cell::Null,
                Cell::Float(f64::NAN),
                Cell::Array(vec![Cell::Text("nested".into())]),
            ]),
            Cell::Other {
                type_name: "tsvector".into(),
                text: "'a':1".into(),
            },
        ]);
        cells
    }

    #[test]
    fn every_variant_and_edge_value_round_trips_through_json() {
        for cell in samples() {
            let json = serde_json::to_string(&cell).expect("Cell serializes");

            let back: Cell = serde_json::from_str(&json).expect("Cell deserializes");

            assert!(
                same(&cell, &back),
                "{cell:?} came back as {back:?} via {json}"
            );
        }
    }

    /// Property-style sweep: arbitrary bit patterns (every float class, every integer magnitude) from a
    /// fixed-seed xorshift generator, so failures reproduce.
    #[test]
    fn arbitrary_ints_floats_and_bytes_round_trip_through_json() {
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..20_000 {
            let bits = next();
            let cells = [
                Cell::Int(i64::from_ne_bytes(bits.to_ne_bytes())),
                Cell::Int(i64::from_ne_bytes(bits.to_ne_bytes()) >> (bits % 64)),
                Cell::Float(f64::from_bits(bits)),
                Cell::Bytes(bits.to_le_bytes()[..(bits % 9) as usize].to_vec()),
            ];
            for cell in cells {
                let json = serde_json::to_string(&cell).expect("Cell serializes");

                let back: Cell = serde_json::from_str(&json).expect("Cell deserializes");

                assert!(
                    same(&cell, &back),
                    "{cell:?} came back as {back:?} via {json}"
                );
            }
        }
    }

    #[test]
    fn accepts_a_safe_integer_sent_as_a_string() {
        let cell: Cell = serde_json::from_value(json!({ "type": "int", "value": "7" })).unwrap();

        assert_eq!(cell, Cell::Int(7));
    }

    #[test]
    fn rejects_an_integer_string_outside_the_64_bit_range() {
        let result: Result<Cell, _> =
            serde_json::from_value(json!({ "type": "int", "value": "9223372036854775808" }));

        assert!(result.is_err());
    }

    #[test]
    fn rejects_a_fractional_number_as_an_int() {
        let result: Result<Cell, _> =
            serde_json::from_value(json!({ "type": "int", "value": 1.5 }));

        assert!(result.is_err());
    }

    #[test]
    fn rejects_an_unknown_float_string() {
        let result: Result<Cell, _> =
            serde_json::from_value(json!({ "type": "float", "value": "inf" }));

        assert!(result.is_err());
    }

    #[test]
    fn rejects_bytes_with_an_odd_number_of_digits() {
        let result: Result<Cell, _> =
            serde_json::from_value(json!({ "type": "bytes", "value": "abc" }));

        assert!(result.is_err());
    }

    #[test]
    fn rejects_bytes_with_non_hex_digits() {
        let result: Result<Cell, _> =
            serde_json::from_value(json!({ "type": "bytes", "value": "zz" }));

        assert!(result.is_err());
    }

    #[test]
    fn accepts_uppercase_hex_bytes() {
        let cell: Cell = serde_json::from_value(json!({ "type": "bytes", "value": "AB" })).unwrap();

        assert_eq!(cell, Cell::Bytes(vec![0xab]));
    }

    #[test]
    fn rejects_an_unknown_type() {
        let result: Result<Cell, _> =
            serde_json::from_value(json!({ "type": "money", "value": "1" }));

        assert!(result.is_err());
    }

    #[test]
    fn serializes_as_tagged_type_and_value() {
        let value = serde_json::to_value(Cell::Int(42)).expect("Cell serializes");

        assert_eq!(value, json!({ "type": "int", "value": 42 }));
    }

    #[test]
    fn serializes_the_largest_safe_integer_as_a_number() {
        let value =
            serde_json::to_value(Cell::Int(9_007_199_254_740_991)).expect("Cell serializes");

        assert_eq!(value["value"], json!(9_007_199_254_740_991_i64));
    }

    #[test]
    fn serializes_the_smallest_safe_integer_as_a_number() {
        let value =
            serde_json::to_value(Cell::Int(-9_007_199_254_740_991)).expect("Cell serializes");

        assert_eq!(value["value"], json!(-9_007_199_254_740_991_i64));
    }

    #[test]
    fn serializes_an_integer_above_the_safe_range_as_a_string() {
        let value =
            serde_json::to_value(Cell::Int(9_007_199_254_740_992)).expect("Cell serializes");

        assert_eq!(value, json!({ "type": "int", "value": "9007199254740992" }));
    }

    #[test]
    fn serializes_an_integer_below_the_safe_range_as_a_string() {
        let value = serde_json::to_value(Cell::Int(i64::MIN)).expect("Cell serializes");

        assert_eq!(value["value"], json!("-9223372036854775808"));
    }

    #[test]
    fn serializes_a_finite_float_as_a_number() {
        let value = serde_json::to_value(Cell::Float(1.5)).expect("Cell serializes");

        assert_eq!(value, json!({ "type": "float", "value": 1.5 }));
    }

    #[test]
    fn serializes_nan_as_a_string() {
        let value = serde_json::to_value(Cell::Float(f64::NAN)).expect("Cell serializes");

        assert_eq!(value["value"], json!("NaN"));
    }

    #[test]
    fn serializes_positive_infinity_as_a_string() {
        let value = serde_json::to_value(Cell::Float(f64::INFINITY)).expect("Cell serializes");

        assert_eq!(value["value"], json!("Infinity"));
    }

    #[test]
    fn serializes_negative_infinity_as_a_string() {
        let value = serde_json::to_value(Cell::Float(f64::NEG_INFINITY)).expect("Cell serializes");

        assert_eq!(value["value"], json!("-Infinity"));
    }

    #[test]
    fn serializes_json_as_the_unparsed_text() {
        let text = r#"{"b":1,"a":12345678901234567890123}"#;

        let value = serde_json::to_value(Cell::Json(text.into())).expect("Cell serializes");

        assert_eq!(value, json!({ "type": "json", "value": text }));
    }

    #[test]
    fn serializes_null_without_value() {
        let value = serde_json::to_value(Cell::Null).expect("Cell serializes");

        assert_eq!(value, json!({ "type": "null" }));
    }

    #[test]
    fn serializes_bytes_as_lowercase_hex() {
        let value =
            serde_json::to_value(Cell::Bytes(vec![0x00, 0xab, 0x10])).expect("Cell serializes");

        assert_eq!(value, json!({ "type": "bytes", "value": "00ab10" }));
    }

    #[test]
    fn serializes_timestamp_tz_in_camel_case() {
        let value = serde_json::to_value(Cell::TimestampTz("2026-10-21T01:56:09-03:00".into()))
            .expect("Cell serializes");

        assert_eq!(value["type"], "timestampTz");
    }
}
