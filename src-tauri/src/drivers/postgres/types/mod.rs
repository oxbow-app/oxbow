//! PostgreSQL types to `Cell`.
//!
//! tokio-postgres always asks the server for results in the binary format, so values are decoded from
//! binary here. Exact types (`numeric`, dates, times, timestamps, intervals) are rendered to text by our own
//! integer code instead of going through `f64` or a date crate, so no digit and no microsecond is lost. The
//! only zone applied is the session's, to `timestamptz`. Each result column gets one `CellDecoder`, chosen once from its type, so the
//! per-row work is a single `match`.
//!
//! | PostgreSQL type                                  | Cell                                          |
//! |--------------------------------------------------|-----------------------------------------------|
//! | NULL (any type)                                  | `Null`                                        |
//! | `bool`                                           | `Bool`                                        |
//! | `int2`, `int4`, `int8`, `oid`                    | `Int`                                         |
//! | `float4`, `float8`                               | `Float`                                       |
//! | `numeric`                                        | `Decimal` (exact text, `NaN`, `Infinity`)     |
//! | `text`, `varchar`, `bpchar`, `name`, `"char"`    | `Text`                                        |
//! | `bytea`                                          | `Bytes`                                       |
//! | `json`, `jsonb`                                  | `Json` (the server's exact text, not parsed)  |
//! | `uuid`                                           | `Uuid` (lowercase, hyphenated)                |
//! | `date`                                           | `Date` (`2026-10-21`)                         |
//! | `time`, `timetz`                                 | `Time` (`01:56:09.5`, `01:56:09-03:00`)       |
//! | `timestamp`                                      | `Timestamp` (`2026-10-21T01:56:09.5`)         |
//! | `timestamptz`                                    | `TimestampTz` (session zone: `…T01:56:09-03:00`) |
//! | arrays of any of these                           | `Array` (nested for multi-dimensional arrays) |
//! | `interval`                                       | `Other` (ISO 8601 duration, `P1DT2H`)         |
//! | `inet`, `cidr`, `macaddr`                        | `Other` (PostgreSQL's text form)              |
//! | enums, domains over unknown types, anything else | `Other` (the value as text when it is UTF-8)  |
//!
//! Domains decode as their base type. A value whose bytes do not match its type (a driver bug, not a user
//! error) becomes `Other` with the raw bytes as `\x…` hex instead of failing the whole query.

mod numeric;
mod temporal;

use std::error::Error;
use std::sync::Arc;

use fallible_iterator::FallibleIterator;
use postgres_protocol::types as wire;
use tokio_postgres::types::{Kind, Type};

use crate::domain::Cell;
use crate::drivers::session_zone::SessionZone;

type DecodeError = Box<dyn Error + Sync + Send>;

/// How one value of a known type is decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scalar {
    Bool,
    Int2,
    Int4,
    Int8,
    Oid,
    Float4,
    Float8,
    Numeric,
    Text,
    Char,
    Bytea,
    Json,
    Jsonb,
    Uuid,
    Date,
    Time,
    TimeTz,
    Timestamp,
    TimestampTz,
    Interval,
    Inet,
    Cidr,
    MacAddr,
    Other,
}

const KNOWN_TYPES: &[(Type, Scalar)] = &[
    (Type::BOOL, Scalar::Bool),
    (Type::INT2, Scalar::Int2),
    (Type::INT4, Scalar::Int4),
    (Type::INT8, Scalar::Int8),
    (Type::OID, Scalar::Oid),
    (Type::FLOAT4, Scalar::Float4),
    (Type::FLOAT8, Scalar::Float8),
    (Type::NUMERIC, Scalar::Numeric),
    (Type::TEXT, Scalar::Text),
    (Type::VARCHAR, Scalar::Text),
    (Type::BPCHAR, Scalar::Text),
    (Type::NAME, Scalar::Text),
    (Type::UNKNOWN, Scalar::Text),
    (Type::CHAR, Scalar::Char),
    (Type::BYTEA, Scalar::Bytea),
    (Type::JSON, Scalar::Json),
    (Type::JSONB, Scalar::Jsonb),
    (Type::UUID, Scalar::Uuid),
    (Type::DATE, Scalar::Date),
    (Type::TIME, Scalar::Time),
    (Type::TIMETZ, Scalar::TimeTz),
    (Type::TIMESTAMP, Scalar::Timestamp),
    (Type::TIMESTAMPTZ, Scalar::TimestampTz),
    (Type::INTERVAL, Scalar::Interval),
    (Type::INET, Scalar::Inet),
    (Type::CIDR, Scalar::Cidr),
    (Type::MACADDR, Scalar::MacAddr),
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Shape {
    Scalar(Scalar),
    Array {
        element: Scalar,
        element_type_name: String,
    },
}

/// Decodes every value of one result column. Built once per column from the column's type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CellDecoder {
    type_name: String,
    shape: Shape,
    /// The session zone `timestamptz` values are shown in.
    zone: Arc<SessionZone>,
}

impl CellDecoder {
    pub(super) fn for_type(ty: &Type, zone: &Arc<SessionZone>) -> Self {
        let base = base_type(ty);
        let shape = match base.kind() {
            Kind::Array(element) => Shape::Array {
                element: scalar_for(element),
                element_type_name: element.name().to_owned(),
            },
            _ => Shape::Scalar(scalar_for(base)),
        };
        Self {
            type_name: ty.name().to_owned(),
            shape,
            zone: Arc::clone(zone),
        }
    }

    /// `raw` is the value in binary format, `None` for SQL NULL.
    pub(super) fn decode(&self, raw: Option<&[u8]>) -> Cell {
        let Some(raw) = raw else {
            return Cell::Null;
        };
        let decoded = match &self.shape {
            Shape::Scalar(scalar) => decode_scalar(*scalar, &self.type_name, raw, &self.zone),
            Shape::Array {
                element,
                element_type_name,
            } => decode_array(*element, element_type_name, raw, &self.zone),
        };
        decoded.unwrap_or_else(|error| {
            log::debug!("could not decode a {} value: {error}", self.type_name);
            raw_other(&self.type_name, raw)
        })
    }
}

/// Domains are sent in their base type's format.
fn base_type(ty: &Type) -> &Type {
    match ty.kind() {
        Kind::Domain(base) => base_type(base),
        _ => ty,
    }
}

fn scalar_for(ty: &Type) -> Scalar {
    let base = base_type(ty);
    KNOWN_TYPES
        .iter()
        .find(|(known, _)| known == base)
        .map_or(Scalar::Other, |(_, scalar)| *scalar)
}

fn decode_scalar(
    scalar: Scalar,
    type_name: &str,
    raw: &[u8],
    zone: &SessionZone,
) -> Result<Cell, DecodeError> {
    let cell = match scalar {
        Scalar::Bool => Cell::Bool(wire::bool_from_sql(raw)?),
        Scalar::Int2 => Cell::Int(i64::from(wire::int2_from_sql(raw)?)),
        Scalar::Int4 => Cell::Int(i64::from(wire::int4_from_sql(raw)?)),
        Scalar::Int8 => Cell::Int(wire::int8_from_sql(raw)?),
        Scalar::Oid => Cell::Int(i64::from(wire::oid_from_sql(raw)?)),
        Scalar::Float4 => Cell::Float(widen_float4(wire::float4_from_sql(raw)?)),
        Scalar::Float8 => Cell::Float(wire::float8_from_sql(raw)?),
        Scalar::Numeric => Cell::Decimal(numeric::format(raw)?),
        Scalar::Text => Cell::Text(wire::text_from_sql(raw)?.to_owned()),
        Scalar::Char => Cell::Text(char_text(wire::char_from_sql(raw)?)),
        Scalar::Bytea => Cell::Bytes(wire::bytea_from_sql(raw).to_vec()),
        Scalar::Json => Cell::Json(wire::text_from_sql(raw)?.to_owned()),
        Scalar::Jsonb => Cell::Json(jsonb_text(raw)?.to_owned()),
        Scalar::Uuid => Cell::Uuid(format_uuid(wire::uuid_from_sql(raw)?)),
        Scalar::Date => Cell::Date(temporal::format_date(wire::date_from_sql(raw)?)),
        Scalar::Time => Cell::Time(temporal::format_time(wire::time_from_sql(raw)?)),
        Scalar::TimeTz => Cell::Time(temporal::format_timetz(raw)?),
        Scalar::Timestamp => {
            Cell::Timestamp(temporal::format_timestamp(wire::timestamp_from_sql(raw)?))
        }
        Scalar::TimestampTz => Cell::TimestampTz(temporal::format_timestamptz(
            wire::timestamp_from_sql(raw)?,
            zone,
        )),
        Scalar::Interval => other(type_name, temporal::format_interval(raw)?),
        Scalar::Inet => other(type_name, format_inet(raw, false)?),
        Scalar::Cidr => other(type_name, format_inet(raw, true)?),
        Scalar::MacAddr => other(type_name, format_macaddr(wire::macaddr_from_sql(raw)?)),
        Scalar::Other => raw_other(type_name, raw),
    };
    Ok(cell)
}

fn decode_array(
    element: Scalar,
    element_type_name: &str,
    raw: &[u8],
    zone: &SessionZone,
) -> Result<Cell, DecodeError> {
    let array = wire::array_from_sql(raw)?;
    let dimensions: Vec<usize> = array
        .dimensions()
        .map(|dimension| Ok(usize::try_from(dimension.len)?))
        .collect()?;
    let cells: Vec<Cell> = array
        .values()
        .map(|value| Ok(decode_element(element, element_type_name, value, zone)))
        .collect()?;
    let expected: usize = dimensions.iter().product();
    if cells.len() != expected && !dimensions.is_empty() {
        return Err("array element count does not match its dimensions".into());
    }
    Ok(nest(cells, &dimensions))
}

fn decode_element(
    element: Scalar,
    type_name: &str,
    raw: Option<&[u8]>,
    zone: &SessionZone,
) -> Cell {
    let Some(raw) = raw else {
        return Cell::Null;
    };
    decode_scalar(element, type_name, raw, zone).unwrap_or_else(|error| {
        log::debug!("could not decode a {type_name} array element: {error}");
        raw_other(type_name, raw)
    })
}

/// Groups row-major elements into nested arrays, innermost dimension first. Lower bounds are not kept.
fn nest(cells: Vec<Cell>, dimensions: &[usize]) -> Cell {
    let mut level = cells;
    for &length in dimensions.iter().skip(1).rev() {
        if length == 0 {
            break;
        }
        let mut grouped = Vec::with_capacity(level.len() / length);
        let mut remaining = level.into_iter();
        loop {
            let chunk: Vec<Cell> = remaining.by_ref().take(length).collect();
            if chunk.is_empty() {
                break;
            }
            grouped.push(Cell::Array(chunk));
        }
        level = grouped;
    }
    Cell::Array(level)
}

/// `f32 as f64` would show `0.1::float4` as `0.10000000149011612`; going through the shortest text that
/// round-trips the `f32` keeps what PostgreSQL itself prints.
fn widen_float4(value: f32) -> f64 {
    value.to_string().parse().unwrap_or(f64::from(value))
}

/// `"char"` is one byte; PostgreSQL prints non-ASCII bytes as `\ooo` and the zero byte as an empty string.
fn char_text(value: i8) -> String {
    let byte = value.cast_unsigned();
    match byte {
        0 => String::new(),
        0x01..=0x7f => char::from(byte).to_string(),
        _ => format!("\\{byte:03o}"),
    }
}

/// jsonb's binary format is a version byte (always 1) followed by the JSON text.
fn jsonb_text(raw: &[u8]) -> Result<&str, DecodeError> {
    let [1, json @ ..] = raw else {
        return Err("unsupported jsonb format version".into());
    };
    Ok(std::str::from_utf8(json)?)
}

fn format_uuid(bytes: [u8; 16]) -> String {
    let mut text = String::with_capacity(36);
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// `inet` omits a full-length netmask (`10.0.0.1`); `cidr` always shows it (`10.0.0.0/8`).
fn format_inet(raw: &[u8], is_cidr: bool) -> Result<String, DecodeError> {
    let inet = wire::inet_from_sql(raw)?;
    let full_mask = if inet.addr().is_ipv4() { 32 } else { 128 };
    if !is_cidr && inet.netmask() == full_mask {
        return Ok(inet.addr().to_string());
    }
    Ok(format!("{}/{}", inet.addr(), inet.netmask()))
}

fn format_macaddr(bytes: [u8; 6]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn other(type_name: &str, text: String) -> Cell {
    Cell::Other {
        type_name: type_name.to_owned(),
        text,
    }
}

/// A type Oxbow does not decode. Enums, `citext`, `xml` and other text-like types are sent as UTF-8 text in
/// binary format too, so readable text is shown as is; anything else is shown as `\x…` hex, like `bytea`.
fn raw_other(type_name: &str, raw: &[u8]) -> Cell {
    let text = match std::str::from_utf8(raw) {
        Ok(text) if is_printable(text) => text.to_owned(),
        _ => hex(raw),
    };
    other(type_name, text)
}

fn is_printable(text: &str) -> bool {
    !text
        .chars()
        .any(|character| character.is_control() && !matches!(character, '\t' | '\n' | '\r'))
}

fn hex(raw: &[u8]) -> String {
    let mut text = String::with_capacity(2 + raw.len() * 2);
    text.push_str("\\x");
    for byte in raw {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// Reads the next `N` bytes of a binary value.
fn take<const N: usize>(raw: &mut &[u8]) -> Result<[u8; N], DecodeError> {
    let Some((head, rest)) = raw.split_first_chunk::<N>() else {
        return Err("value is shorter than its type requires".into());
    };
    *raw = rest;
    Ok(*head)
}

#[cfg(test)]
mod tests {
    use bytes::BytesMut;
    use postgres_protocol::IsNull;
    use postgres_protocol::types as wire;
    use tokio_postgres::types::{Kind, ToSql, Type};

    use std::sync::Arc;

    use super::CellDecoder;
    use crate::domain::Cell;
    use crate::drivers::session_zone::SessionZone;

    fn decoder(ty: &Type) -> CellDecoder {
        CellDecoder::for_type(ty, &Arc::new(SessionZone::parse("UTC")))
    }

    fn encode<T: ToSql>(value: T, ty: &Type) -> Vec<u8> {
        let mut buf = BytesMut::new();
        value.to_sql(ty, &mut buf).expect("test value encodes");
        buf.to_vec()
    }

    fn decode(ty: &Type, raw: &[u8]) -> Cell {
        decoder(ty).decode(Some(raw))
    }

    fn other(type_name: &str, text: &str) -> Cell {
        Cell::Other {
            type_name: type_name.to_owned(),
            text: text.to_owned(),
        }
    }

    fn int4_array(dimensions: &[i32], values: &[Option<i32>]) -> Vec<u8> {
        let mut buf = BytesMut::new();
        wire::array_to_sql(
            dimensions.iter().map(|&len| wire::ArrayDimension {
                len,
                lower_bound: 1,
            }),
            Type::INT4.oid(),
            values.iter(),
            |value, buf| match value {
                Some(value) => {
                    wire::int4_to_sql(*value, buf);
                    Ok(IsNull::No)
                }
                None => Ok(IsNull::Yes),
            },
            &mut buf,
        )
        .expect("test array encodes");
        buf.to_vec()
    }

    #[test]
    fn maps_null_of_any_type_to_null() {
        assert_eq!(decoder(&Type::INT4).decode(None), Cell::Null);
        assert_eq!(decoder(&Type::JSONB).decode(None), Cell::Null);
    }

    #[test]
    fn maps_bool() {
        assert_eq!(
            decode(&Type::BOOL, &encode(true, &Type::BOOL)),
            Cell::Bool(true)
        );
    }

    #[test]
    fn maps_every_integer_width_to_int() {
        assert_eq!(
            decode(&Type::INT2, &encode(-7_i16, &Type::INT2)),
            Cell::Int(-7)
        );
        assert_eq!(
            decode(&Type::INT4, &encode(70_000_i32, &Type::INT4)),
            Cell::Int(70_000)
        );
        assert_eq!(
            decode(&Type::INT8, &encode(i64::MAX, &Type::INT8)),
            Cell::Int(i64::MAX)
        );
        assert_eq!(
            decode(&Type::OID, &encode(u32::MAX, &Type::OID)),
            Cell::Int(i64::from(u32::MAX))
        );
    }

    #[test]
    fn maps_float8() {
        assert_eq!(
            decode(&Type::FLOAT8, &encode(1.5_f64, &Type::FLOAT8)),
            Cell::Float(1.5)
        );
    }

    #[test]
    fn maps_float4_to_its_shortest_decimal_value() {
        assert_eq!(
            decode(&Type::FLOAT4, &encode(0.1_f32, &Type::FLOAT4)),
            Cell::Float(0.1)
        );
    }

    #[test]
    fn maps_numeric_to_exact_decimal_text() {
        // 123.45: one integer group (123), one fraction group (4500), scale 2.
        let raw = [0, 2, 0, 0, 0, 0, 0, 2, 0, 123, 0x11, 0x94];

        assert_eq!(decode(&Type::NUMERIC, &raw), Cell::Decimal("123.45".into()));
    }

    #[test]
    fn maps_every_character_type_to_text() {
        for ty in [Type::TEXT, Type::VARCHAR, Type::BPCHAR, Type::NAME] {
            assert_eq!(
                decode(&ty, &encode("héllo", &ty)),
                Cell::Text("héllo".into())
            );
        }
    }

    #[test]
    fn maps_single_byte_char_to_text() {
        assert_eq!(decode(&Type::CHAR, b"r"), Cell::Text("r".into()));
        assert_eq!(decode(&Type::CHAR, &[0xe9]), Cell::Text("\\351".into()));
    }

    #[test]
    fn maps_bytea_to_bytes() {
        assert_eq!(
            decode(&Type::BYTEA, &[0x00, 0xff]),
            Cell::Bytes(vec![0x00, 0xff])
        );
    }

    #[test]
    fn maps_json_to_its_exact_text() {
        assert_eq!(
            decode(&Type::JSON, br#"{"a":[1,true]}"#),
            Cell::Json(r#"{"a":[1,true]}"#.into())
        );
    }

    #[test]
    fn maps_jsonb_to_its_text_without_the_version_byte() {
        assert_eq!(
            decode(&Type::JSONB, b"\x01{\"a\": null}"),
            Cell::Json(r#"{"a": null}"#.into())
        );
    }

    #[test]
    fn keeps_every_digit_of_a_big_json_number() {
        let text = "[12345678901234567890123456789.000000000000000001]";

        assert_eq!(
            decode(&Type::JSON, text.as_bytes()),
            Cell::Json(text.into())
        );
    }

    #[test]
    fn keeps_json_key_order_and_duplicate_keys() {
        let text = r#"{"b":1,"a":2,"b":3}"#;

        assert_eq!(
            decode(&Type::JSON, text.as_bytes()),
            Cell::Json(text.into())
        );
    }

    #[test]
    fn keeps_deeply_nested_json_as_json() {
        let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));

        assert_eq!(decode(&Type::JSON, deep.as_bytes()), Cell::Json(deep));
    }

    #[test]
    fn falls_back_to_hex_for_an_unknown_jsonb_version() {
        assert_eq!(decode(&Type::JSONB, b"\x02{}"), other("jsonb", "\\x027b7d"));
    }

    #[test]
    fn maps_uuid_to_hyphenated_lowercase_text() {
        let raw = [
            0x12, 0x3e, 0x45, 0x67, 0xe8, 0x9b, 0x12, 0xd3, 0xa4, 0x56, 0x42, 0x66, 0x14, 0x17,
            0x40, 0x00,
        ];

        assert_eq!(
            decode(&Type::UUID, &raw),
            Cell::Uuid("123e4567-e89b-12d3-a456-426614174000".into())
        );
    }

    #[test]
    fn maps_date_and_times() {
        assert_eq!(
            decode(&Type::DATE, &9790_i32.to_be_bytes()),
            Cell::Date("2026-10-21".into())
        );
        assert_eq!(
            decode(&Type::TIME, &3_600_000_000_i64.to_be_bytes()),
            Cell::Time("01:00:00".into())
        );
        let timetz = [0_i64.to_be_bytes().as_slice(), &(-7200_i32).to_be_bytes()].concat();
        assert_eq!(
            decode(&Type::TIMETZ, &timetz),
            Cell::Time("00:00:00+02:00".into())
        );
    }

    #[test]
    fn maps_timestamps() {
        assert_eq!(
            decode(&Type::TIMESTAMP, &0_i64.to_be_bytes()),
            Cell::Timestamp("2000-01-01T00:00:00".into())
        );
        assert_eq!(
            decode(&Type::TIMESTAMPTZ, &0_i64.to_be_bytes()),
            Cell::TimestampTz("2000-01-01T00:00:00+00:00".into())
        );
    }

    #[test]
    fn timestamptz_arrays_use_the_session_zone_for_every_element() {
        let decoder = CellDecoder::for_type(
            &Type::TIMESTAMPTZ_ARRAY,
            &Arc::new(SessionZone::parse("+05:30")),
        );
        let mut raw = BytesMut::new();
        wire::array_to_sql(
            [wire::ArrayDimension {
                len: 2,
                lower_bound: 1,
            }],
            Type::TIMESTAMPTZ.oid(),
            [Some(0_i64), None],
            |value, buf| match value {
                Some(micros) => {
                    buf.extend_from_slice(&micros.to_be_bytes());
                    Ok(IsNull::No)
                }
                None => Ok(IsNull::Yes),
            },
            &mut raw,
        )
        .expect("test array encodes");

        assert_eq!(
            decoder.decode(Some(&raw)),
            Cell::Array(vec![
                Cell::TimestampTz("2000-01-01T05:30:00+05:30".into()),
                Cell::Null
            ])
        );
    }

    #[test]
    fn maps_interval_to_other_with_an_iso_duration() {
        let raw = [
            7_200_000_000_i64.to_be_bytes().as_slice(),
            &1_i32.to_be_bytes(),
            &0_i32.to_be_bytes(),
        ]
        .concat();

        assert_eq!(decode(&Type::INTERVAL, &raw), other("interval", "P1DT2H"));
    }

    #[test]
    fn maps_network_types_to_other_with_postgres_text() {
        let host = [2, 32, 0, 4, 10, 0, 0, 1];
        let network = [2, 8, 1, 4, 10, 0, 0, 0];

        assert_eq!(decode(&Type::INET, &host), other("inet", "10.0.0.1"));
        assert_eq!(decode(&Type::CIDR, &network), other("cidr", "10.0.0.0/8"));
        assert_eq!(
            decode(&Type::MACADDR, &[0x08, 0x00, 0x2b, 0x01, 0x02, 0x03]),
            other("macaddr", "08:00:2b:01:02:03")
        );
    }

    #[test]
    fn maps_a_one_dimensional_array_with_nulls() {
        let raw = int4_array(&[3], &[Some(1), None, Some(3)]);

        assert_eq!(
            decode(&Type::INT4_ARRAY, &raw),
            Cell::Array(vec![Cell::Int(1), Cell::Null, Cell::Int(3)])
        );
    }

    #[test]
    fn maps_a_two_dimensional_array_to_nested_arrays() {
        let raw = int4_array(
            &[2, 3],
            &[Some(1), Some(2), Some(3), Some(4), Some(5), Some(6)],
        );

        assert_eq!(
            decode(&Type::INT4_ARRAY, &raw),
            Cell::Array(vec![
                Cell::Array(vec![Cell::Int(1), Cell::Int(2), Cell::Int(3)]),
                Cell::Array(vec![Cell::Int(4), Cell::Int(5), Cell::Int(6)]),
            ])
        );
    }

    #[test]
    fn maps_an_empty_array() {
        let raw = int4_array(&[], &[]);

        assert_eq!(decode(&Type::INT4_ARRAY, &raw), Cell::Array(vec![]));
    }

    #[test]
    fn maps_text_arrays_through_their_element_type() {
        let raw = encode(vec!["a", "b"], &Type::TEXT_ARRAY);

        assert_eq!(
            decode(&Type::TEXT_ARRAY, &raw),
            Cell::Array(vec![Cell::Text("a".into()), Cell::Text("b".into())])
        );
    }

    #[test]
    fn maps_an_enum_to_other_with_its_label() {
        let mood = Type::new(
            "mood".into(),
            90_001,
            Kind::Enum(vec!["happy".into(), "sad".into()]),
            "public".into(),
        );

        assert_eq!(decode(&mood, b"happy"), other("mood", "happy"));
    }

    #[test]
    fn maps_a_domain_like_its_base_type() {
        let email = Type::new(
            "email".into(),
            90_002,
            Kind::Domain(Type::TEXT),
            "public".into(),
        );

        assert_eq!(decode(&email, b"a@b.c"), Cell::Text("a@b.c".into()));
    }

    #[test]
    fn maps_an_unknown_binary_type_to_other_with_hex() {
        assert_eq!(
            decode(&Type::POINT, &[0x00, 0x01]),
            other("point", "\\x0001")
        );
    }

    #[test]
    fn falls_back_to_hex_when_a_value_does_not_match_its_type() {
        assert_eq!(decode(&Type::INT4, &[0x01]), other("int4", "\\x01"));
    }
}
