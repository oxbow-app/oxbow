//! MySQL values to `Cell`.
//!
//! Statements run as prepared statements (binary protocol) and fall back to the text protocol only for the
//! few statements MySQL cannot prepare (see `session.rs`). In the binary protocol integers, floats, dates and
//! times arrive as native values and everything else as bytes; in the text protocol every value is the
//! server's text. Each decoder accepts both, so one decoder per column covers either protocol. Exact values
//! are kept as MySQL's own text (decimals, times) or rendered to exactly the text MySQL prints (dates and
//! timestamps from the binary protocol use the column's fractional-second precision), so nothing is lost to
//! `f64` or to a time zone.
//!
//! | MySQL type                                         | Cell                                              |
//! |----------------------------------------------------|---------------------------------------------------|
//! | NULL (any type)                                    | `Null`                                            |
//! | `TINYINT` … `BIGINT` (incl. `TINYINT(1)`), `YEAR`  | `Int`                                             |
//! | `BIGINT UNSIGNED` above `i64::MAX`                 | `Decimal` (all digits)                            |
//! | `BIT(n)`                                           | `Int` (as an unsigned number; `Decimal` above `i64::MAX`) |
//! | `DECIMAL`                                          | `Decimal` (the server's exact text)               |
//! | `FLOAT`, `DOUBLE`                                  | `Float`                                           |
//! | `CHAR`, `VARCHAR`, `TEXT`, `ENUM`, `SET`           | `Text`                                            |
//! | `BINARY`, `VARBINARY`, `BLOB` (binary charset)     | `Bytes`                                           |
//! | `JSON`                                             | `Json` (the server's exact text, not parsed)      |
//! | `DATE`                                             | `Date` (`2026-10-21`)                             |
//! | `TIME`                                             | `Time` (the server's text: `-838:59:59`, `01:56:09.500`) |
//! | `DATETIME`                                         | `Timestamp` (`2026-10-21T01:56:09.500`)           |
//! | `TIMESTAMP`                                        | `TimestampTz` (`2026-10-21T01:56:09.500-03:00`)   |
//! | zero or partial dates (`0000-00-00`, `2026-00-01`) | `Text` (the server's text)                        |
//! | `GEOMETRY` and its subtypes                        | `Other` (WKT, see `geometry.rs`; else `0x…` hex)  |
//! | `VECTOR`, anything else                            | `Other` (text when UTF-8, else `0x…` hex)         |
//!
//! Text and binary columns share wire types (`VARCHAR`/`VARBINARY`, `TEXT`/`BLOB`), so they are told apart by
//! the column's character set: binary strings use the `binary` charset (63). `BINARY_FLAG` is not enough, MySQL
//! also sets it for text columns with a `_bin` collation.
//!
//! `TIMESTAMP` is an instant: the server converts it to the session time zone and sends the wall-clock reading
//! without an offset, so the driver adds the offset the session zone had at that reading (`zone.rs`). Daylight
//! saving time ends with one hour that happens twice; the reading cannot say which, and the first occurrence
//! (the daylight saving offset) is used. When the session zone has no known offset (`SYSTEM` with an
//! abbreviation such as `CEST`), the value stays a `Timestamp` without an offset rather than guessing one.
//! `DATETIME` has no zone and never gets an offset.
//!
//! `BIT` is a number rather than bytes so `BIT(1)` reads as `0`/`1` and a value edited in the grid binds back
//! as an integer, which MySQL stores bit for bit (a string would be stored as its character codes).

use mysql_async::consts::{ColumnFlags, ColumnType};
use mysql_async::{Column, Value};

use std::sync::Arc;

use crate::domain::{Cell, ColumnMeta, ColumnSource};
use crate::drivers::session_zone::{SessionZone, format_offset};

use super::geometry::{WktStyle, geometry_text};

/// The `binary` character set: the column holds bytes, not text.
const BINARY_CHARSET: u16 = 63;
/// MySQL's largest fractional-second precision.
const MAX_FSP: u8 = 6;

/// How one column's values are decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Integer,
    Bit,
    Decimal,
    /// `FLOAT`: binary values are `f32`.
    Float,
    Double,
    Date,
    Time,
    /// `DATETIME`: a wall-clock reading with no zone.
    Timestamp,
    /// `TIMESTAMP`: an instant shown in the session's time zone.
    ZonedTimestamp,
    Json,
    Text,
    Bytes,
    Geometry,
    Other,
}

/// Decodes every value of one result column. Built once per column from its metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CellDecoder {
    kind: Kind,
    type_name: String,
    /// Fractional-second digits the server prints for temporal columns; `None` when unknown.
    fsp: Option<u8>,
    /// The session zone `TIMESTAMP` readings are in.
    zone: Arc<SessionZone>,
    /// How geometries are written as WKT.
    wkt_style: Arc<WktStyle>,
}

impl CellDecoder {
    pub(super) fn for_column(
        column: &Column,
        zone: &Arc<SessionZone>,
        wkt_style: &Arc<WktStyle>,
    ) -> Self {
        let fsp = Some(column.decimals()).filter(|digits| *digits <= MAX_FSP);
        Self {
            kind: kind_of(column),
            type_name: type_name(column),
            fsp,
            zone: Arc::clone(zone),
            wkt_style: Arc::clone(wkt_style),
        }
    }

    pub(super) fn type_name(&self) -> &str {
        &self.type_name
    }

    pub(super) fn decode(&self, value: Value) -> Cell {
        if value == Value::NULL {
            return Cell::Null;
        }
        match self.kind {
            Kind::Integer => self.integer(value),
            Kind::Bit => self.bit(value),
            Kind::Decimal => self.decimal(value),
            Kind::Float => self.float(value, true),
            Kind::Double => self.float(value, false),
            Kind::Date => self.date(value),
            Kind::Time => self.time(value),
            Kind::Timestamp => self.timestamp(value),
            Kind::ZonedTimestamp => self.zoned_timestamp(value),
            Kind::Json => self.text_like(value, Cell::Json),
            Kind::Text => self.text_like(value, Cell::Text),
            Kind::Bytes => match value {
                Value::Bytes(bytes) => Cell::Bytes(bytes),
                other => self.other(other),
            },
            Kind::Geometry => self.geometry(value),
            Kind::Other => self.other(value),
        }
    }

    /// WKT when the bytes are a geometry MySQL could have stored; anything else stays hex like `Other`.
    fn geometry(&self, value: Value) -> Cell {
        let Value::Bytes(bytes) = &value else {
            return self.other(value);
        };
        match geometry_text(bytes, &self.wkt_style) {
            Some(text) => self.other_text(&text),
            None => self.other_text(&hex(bytes)),
        }
    }

    fn integer(&self, value: Value) -> Cell {
        match value {
            Value::Int(number) => Cell::Int(number),
            Value::UInt(number) => unsigned(number),
            Value::Bytes(text) => match std::str::from_utf8(&text) {
                Ok(digits) => integer_text(digits).unwrap_or_else(|| self.other_text(digits)),
                Err(_) => self.other(Value::Bytes(text)),
            },
            other => self.other(other),
        }
    }

    /// `BIT(n)` arrives as `ceil(n / 8)` big-endian bytes in both protocols.
    fn bit(&self, value: Value) -> Cell {
        let Value::Bytes(bytes) = value else {
            return self.other(value);
        };
        if bytes.len() > 8 {
            return self.other(Value::Bytes(bytes));
        }
        let number = bytes
            .iter()
            .fold(0_u64, |number, byte| (number << 8) | u64::from(*byte));
        unsigned(number)
    }

    fn decimal(&self, value: Value) -> Cell {
        match value {
            Value::Bytes(text) => match String::from_utf8(text) {
                Ok(text) => Cell::Decimal(text),
                Err(error) => self.other(Value::Bytes(error.into_bytes())),
            },
            Value::Int(number) => Cell::Decimal(number.to_string()),
            Value::UInt(number) => Cell::Decimal(number.to_string()),
            other => self.other(other),
        }
    }

    fn float(&self, value: Value, single: bool) -> Cell {
        match value {
            Value::Float(number) => Cell::Float(widen_float(number)),
            Value::Double(number) if single => {
                // A FLOAT computed as double; keep what the f32 would print.
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "the column is FLOAT, so the value is an f32 widened by the server"
                )]
                let narrowed = number as f32;
                Cell::Float(widen_float(narrowed))
            }
            Value::Double(number) => Cell::Float(number),
            Value::Bytes(text) => match std::str::from_utf8(&text).map(str::parse::<f64>) {
                Ok(Ok(number)) => Cell::Float(number),
                _ => self.other(Value::Bytes(text)),
            },
            other => self.other(other),
        }
    }

    fn date(&self, value: Value) -> Cell {
        match value {
            Value::Date(year, month, day, ..) => {
                let text = format!("{year:04}-{month:02}-{day:02}");
                if is_real_date(month, day) {
                    Cell::Date(text)
                } else {
                    Cell::Text(text)
                }
            }
            Value::Bytes(text) => match String::from_utf8(text) {
                Ok(text) if text_is_real_date(&text) => Cell::Date(text),
                Ok(text) => Cell::Text(text),
                Err(error) => self.other(Value::Bytes(error.into_bytes())),
            },
            other => self.other(other),
        }
    }

    fn time(&self, value: Value) -> Cell {
        match value {
            Value::Time(negative, days, hours, minutes, seconds, micros) => {
                let hours = u64::from(days) * 24 + u64::from(hours);
                let sign = if negative { "-" } else { "" };
                let mut text = format!("{sign}{hours:02}:{minutes:02}:{seconds:02}");
                self.push_fraction(&mut text, micros);
                Cell::Time(text)
            }
            Value::Bytes(text) => self.text_like(Value::Bytes(text), Cell::Time),
            other => self.other(other),
        }
    }

    fn timestamp(&self, value: Value) -> Cell {
        match self.timestamp_text(value) {
            Ok(text) => timestamp_cell(text),
            Err(cell) => cell,
        }
    }

    /// A `TIMESTAMP`: the reading plus the session zone's offset at that reading. Without a usable offset
    /// (zone unknown, or a reading the zone library rejects) it stays a plain `Timestamp`.
    fn zoned_timestamp(&self, value: Value) -> Cell {
        let text = match self.timestamp_text(value) {
            Ok(text) => text,
            Err(cell) => return cell,
        };
        match timestamp_cell(text) {
            Cell::Timestamp(iso) => match zoned_iso(&iso, &self.zone) {
                Some(zoned) => Cell::TimestampTz(zoned),
                None => Cell::Timestamp(iso),
            },
            other => other,
        }
    }

    /// The server's text for a temporal value, or the `Other` cell for one that is not.
    fn timestamp_text(&self, value: Value) -> Result<String, Cell> {
        match value {
            Value::Date(year, month, day, hour, minute, second, micros) => {
                let mut text =
                    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}");
                self.push_fraction(&mut text, micros);
                Ok(text)
            }
            Value::Bytes(text) => String::from_utf8(text)
                .map_err(|error| self.other(Value::Bytes(error.into_bytes()))),
            other => Err(self.other(other)),
        }
    }

    /// UTF-8 text in the given variant; bytes that are not UTF-8 (only possible when the session's
    /// `character_set_results` was changed) are kept as bytes rather than altered.
    fn text_like(&self, value: Value, variant: fn(String) -> Cell) -> Cell {
        match value {
            Value::Bytes(bytes) => match String::from_utf8(bytes) {
                Ok(text) => variant(text),
                Err(error) => Cell::Bytes(error.into_bytes()),
            },
            other => self.other(other),
        }
    }

    /// The fraction MySQL prints for this column: exactly `fsp` digits. With an unknown precision (computed
    /// expressions), the microseconds without trailing zeros.
    fn push_fraction(&self, text: &mut String, micros: u32) {
        let digits = format!("{micros:06}");
        match self.fsp {
            Some(0) => {}
            Some(fsp) => {
                text.push('.');
                text.push_str(&digits[..usize::from(fsp)]);
            }
            None if micros == 0 => {}
            None => {
                text.push('.');
                text.push_str(digits.trim_end_matches('0'));
            }
        }
    }

    fn other(&self, value: Value) -> Cell {
        let text = match value {
            Value::Bytes(bytes) => match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(error) => hex(error.as_bytes()),
            },
            Value::NULL => return Cell::Null,
            Value::Int(number) => number.to_string(),
            Value::UInt(number) => number.to_string(),
            Value::Float(number) => number.to_string(),
            Value::Double(number) => number.to_string(),
            // Not reachable for the kinds that call this, but rendered rather than dropped.
            date @ Value::Date(..) => date.as_sql(true).trim_matches('\'').to_owned(),
            time @ Value::Time(..) => time.as_sql(true).trim_matches('\'').to_owned(),
        };
        self.other_text(&text)
    }

    fn other_text(&self, text: &str) -> Cell {
        Cell::Other {
            type_name: self.type_name.clone(),
            text: text.to_owned(),
        }
    }
}

/// The column metadata of a query result. MySQL reports nullability (`NOT_NULL_FLAG`) only for plain column
/// references, so it is left unknown like PostgreSQL's. MySQL sends each field's source (`org_table`,
/// `org_name`) with the result, and `PRI_KEY_FLAG` on a column of its table's primary key, so both are always
/// filled.
pub(super) fn result_column(column: &Column, decoder: &CellDecoder) -> ColumnMeta {
    let source = column_source(column);
    ColumnMeta {
        name: column.name_str().into_owned(),
        type_name: decoder.type_name().to_owned(),
        nullable: None,
        is_primary_key: source.is_some() && column.flags().contains(ColumnFlags::PRI_KEY_FLAG),
        source,
    }
}

/// The table column a result field reads; `None` for a computed value, which has no original table.
fn column_source(column: &Column) -> Option<ColumnSource> {
    let table = column.org_table_str();
    let name = column.org_name_str();
    if table.is_empty() || name.is_empty() {
        return None;
    }
    Some(ColumnSource {
        schema: column.schema_str().into_owned(),
        table: table.into_owned(),
        column: name.into_owned(),
    })
}

fn kind_of(column: &Column) -> Kind {
    let binary = column.character_set() == BINARY_CHARSET;
    let flags = column.flags();
    match column.column_type() {
        ColumnType::MYSQL_TYPE_TINY
        | ColumnType::MYSQL_TYPE_SHORT
        | ColumnType::MYSQL_TYPE_INT24
        | ColumnType::MYSQL_TYPE_LONG
        | ColumnType::MYSQL_TYPE_LONGLONG
        | ColumnType::MYSQL_TYPE_YEAR => Kind::Integer,
        ColumnType::MYSQL_TYPE_BIT => Kind::Bit,
        ColumnType::MYSQL_TYPE_DECIMAL | ColumnType::MYSQL_TYPE_NEWDECIMAL => Kind::Decimal,
        ColumnType::MYSQL_TYPE_FLOAT => Kind::Float,
        ColumnType::MYSQL_TYPE_DOUBLE => Kind::Double,
        ColumnType::MYSQL_TYPE_DATE | ColumnType::MYSQL_TYPE_NEWDATE => Kind::Date,
        ColumnType::MYSQL_TYPE_TIME | ColumnType::MYSQL_TYPE_TIME2 => Kind::Time,
        ColumnType::MYSQL_TYPE_DATETIME | ColumnType::MYSQL_TYPE_DATETIME2 => Kind::Timestamp,
        ColumnType::MYSQL_TYPE_TIMESTAMP | ColumnType::MYSQL_TYPE_TIMESTAMP2 => {
            Kind::ZonedTimestamp
        }
        ColumnType::MYSQL_TYPE_JSON => Kind::Json,
        ColumnType::MYSQL_TYPE_GEOMETRY => Kind::Geometry,
        ColumnType::MYSQL_TYPE_ENUM | ColumnType::MYSQL_TYPE_SET => Kind::Text,
        ColumnType::MYSQL_TYPE_STRING
            if flags.intersects(ColumnFlags::ENUM_FLAG | ColumnFlags::SET_FLAG) =>
        {
            Kind::Text
        }
        ColumnType::MYSQL_TYPE_STRING
        | ColumnType::MYSQL_TYPE_VAR_STRING
        | ColumnType::MYSQL_TYPE_VARCHAR
        | ColumnType::MYSQL_TYPE_TINY_BLOB
        | ColumnType::MYSQL_TYPE_MEDIUM_BLOB
        | ColumnType::MYSQL_TYPE_LONG_BLOB
        | ColumnType::MYSQL_TYPE_BLOB => {
            if binary {
                Kind::Bytes
            } else {
                Kind::Text
            }
        }
        _ => Kind::Other,
    }
}

/// A SQL-like name for the column's type. Result metadata only has the wire type, so `TEXT` and `MEDIUMTEXT`
/// both read `text`; `columns()` reports the declared type of table columns.
fn type_name(column: &Column) -> String {
    let binary = column.character_set() == BINARY_CHARSET;
    let flags = column.flags();
    let unsigned = flags.contains(ColumnFlags::UNSIGNED_FLAG);
    let name = match column.column_type() {
        ColumnType::MYSQL_TYPE_TINY => "tinyint",
        ColumnType::MYSQL_TYPE_SHORT => "smallint",
        ColumnType::MYSQL_TYPE_INT24 => "mediumint",
        ColumnType::MYSQL_TYPE_LONG => "int",
        ColumnType::MYSQL_TYPE_LONGLONG => "bigint",
        ColumnType::MYSQL_TYPE_YEAR => return "year".to_owned(),
        ColumnType::MYSQL_TYPE_BIT => "bit",
        ColumnType::MYSQL_TYPE_DECIMAL | ColumnType::MYSQL_TYPE_NEWDECIMAL => "decimal",
        ColumnType::MYSQL_TYPE_FLOAT => "float",
        ColumnType::MYSQL_TYPE_DOUBLE => "double",
        ColumnType::MYSQL_TYPE_NULL => "null",
        ColumnType::MYSQL_TYPE_DATE | ColumnType::MYSQL_TYPE_NEWDATE => "date",
        ColumnType::MYSQL_TYPE_TIME | ColumnType::MYSQL_TYPE_TIME2 => "time",
        ColumnType::MYSQL_TYPE_DATETIME | ColumnType::MYSQL_TYPE_DATETIME2 => "datetime",
        ColumnType::MYSQL_TYPE_TIMESTAMP | ColumnType::MYSQL_TYPE_TIMESTAMP2 => "timestamp",
        ColumnType::MYSQL_TYPE_JSON => "json",
        ColumnType::MYSQL_TYPE_ENUM => "enum",
        ColumnType::MYSQL_TYPE_SET => "set",
        ColumnType::MYSQL_TYPE_STRING if flags.contains(ColumnFlags::ENUM_FLAG) => "enum",
        ColumnType::MYSQL_TYPE_STRING if flags.contains(ColumnFlags::SET_FLAG) => "set",
        ColumnType::MYSQL_TYPE_STRING if binary => "binary",
        ColumnType::MYSQL_TYPE_STRING => "char",
        ColumnType::MYSQL_TYPE_VAR_STRING | ColumnType::MYSQL_TYPE_VARCHAR if binary => "varbinary",
        ColumnType::MYSQL_TYPE_VAR_STRING | ColumnType::MYSQL_TYPE_VARCHAR => "varchar",
        ColumnType::MYSQL_TYPE_TINY_BLOB
        | ColumnType::MYSQL_TYPE_MEDIUM_BLOB
        | ColumnType::MYSQL_TYPE_LONG_BLOB
        | ColumnType::MYSQL_TYPE_BLOB
            if binary =>
        {
            "blob"
        }
        ColumnType::MYSQL_TYPE_TINY_BLOB
        | ColumnType::MYSQL_TYPE_MEDIUM_BLOB
        | ColumnType::MYSQL_TYPE_LONG_BLOB
        | ColumnType::MYSQL_TYPE_BLOB => "text",
        ColumnType::MYSQL_TYPE_GEOMETRY => "geometry",
        ColumnType::MYSQL_TYPE_VECTOR => "vector",
        _ => "unknown",
    };
    let is_integer = matches!(
        column.column_type(),
        ColumnType::MYSQL_TYPE_TINY
            | ColumnType::MYSQL_TYPE_SHORT
            | ColumnType::MYSQL_TYPE_INT24
            | ColumnType::MYSQL_TYPE_LONG
            | ColumnType::MYSQL_TYPE_LONGLONG
    );
    if unsigned && is_integer {
        return format!("{name} unsigned");
    }
    name.to_owned()
}

/// An unsigned value as `Int` while it fits, as `Decimal` above `i64::MAX` so no digit is lost.
fn unsigned(number: u64) -> Cell {
    i64::try_from(number).map_or_else(|_| Cell::Decimal(number.to_string()), Cell::Int)
}

/// Integer text from the text protocol: `Int`, or `Decimal` for unsigned values above `i64::MAX`.
fn integer_text(digits: &str) -> Option<Cell> {
    if let Ok(number) = digits.parse::<i64>() {
        return Some(Cell::Int(number));
    }
    digits.parse::<u64>().ok().map(unsigned)
}

/// `as f64` would show `FLOAT` 0.1 as `0.10000000149011612`; the shortest text that round-trips the `f32` is
/// what MySQL itself prints.
fn widen_float(value: f32) -> f64 {
    value.to_string().parse().unwrap_or(f64::from(value))
}

/// MySQL accepts dates with a zero month or day (`0000-00-00`, `2026-10-00`) unless `NO_ZERO_DATE` and
/// `NO_ZERO_IN_DATE` forbid them; they are not ISO 8601 dates, so they stay text.
fn is_real_date(month: u8, day: u8) -> bool {
    month != 0 && day != 0
}

/// Whether `YYYY-MM-DD…` text has a non-zero month and day.
fn text_is_real_date(text: &str) -> bool {
    let month = text.get(5..7).and_then(|month| month.parse::<u8>().ok());
    let day = text.get(8..10).and_then(|day| day.parse::<u8>().ok());
    matches!((month, day), (Some(month), Some(day)) if is_real_date(month, day))
}

/// A `DATETIME`/`TIMESTAMP` in MySQL's text (`2026-10-21 01:56:09.500`) as ISO 8601 (`2026-10-21T01:56:09.500`);
/// zero dates keep the server's text.
fn timestamp_cell(text: String) -> Cell {
    if !text_is_real_date(&text) {
        return Cell::Text(text);
    }
    Cell::Timestamp(text.replacen(' ', "T", 1))
}

/// `2026-10-21T01:56:09.500` plus the zone's offset at that reading; `None` when the zone has no offset.
fn zoned_iso(iso: &str, zone: &SessionZone) -> Option<String> {
    let number = |range: std::ops::Range<usize>| iso.get(range)?.parse::<i8>().ok();
    let year = iso.get(0..4)?.parse::<i16>().ok()?;
    let offset = zone.offset_for_local(
        (year, number(5..7)?, number(8..10)?),
        (number(11..13)?, number(14..16)?, number(17..19)?),
    )?;
    Some(format!("{iso}{}", format_offset(offset)))
}

fn hex(bytes: &[u8]) -> String {
    let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("0x{digits}")
}

#[cfg(test)]
mod tests {
    use mysql_async::consts::{ColumnFlags, ColumnType};
    use mysql_async::{Column, Value};

    use std::sync::Arc;

    use super::{BINARY_CHARSET, CellDecoder};
    use crate::domain::Cell;
    use crate::drivers::mysql::zone;
    use crate::drivers::session_zone::SessionZone;

    const UTF8MB4: u16 = 255;

    fn column(column_type: ColumnType) -> Column {
        Column::new(column_type).with_character_set(UTF8MB4)
    }

    fn binary(column_type: ColumnType) -> Column {
        Column::new(column_type).with_character_set(BINARY_CHARSET)
    }

    fn decode(column: &Column, value: Value) -> Cell {
        decode_in(column, value, &zone::resolve("SYSTEM", "UTC"))
    }

    fn decoder(column: &Column) -> CellDecoder {
        CellDecoder::for_column(
            column,
            &Arc::new(zone::resolve("SYSTEM", "UTC")),
            &Arc::default(),
        )
    }

    fn decode_in(column: &Column, value: Value, zone: &SessionZone) -> Cell {
        CellDecoder::for_column(column, &Arc::new(zone.clone()), &Arc::default()).decode(value)
    }

    fn text(value: &str) -> Value {
        Value::Bytes(value.as_bytes().to_vec())
    }

    #[test]
    fn null_is_null_for_every_type() {
        for column_type in [
            ColumnType::MYSQL_TYPE_LONG,
            ColumnType::MYSQL_TYPE_JSON,
            ColumnType::MYSQL_TYPE_DATE,
            ColumnType::MYSQL_TYPE_NULL,
        ] {
            assert_eq!(decode(&column(column_type), Value::NULL), Cell::Null);
        }
    }

    #[test]
    fn signed_integers_are_ints_in_both_protocols() {
        let int = binary(ColumnType::MYSQL_TYPE_LONGLONG);

        assert_eq!(decode(&int, Value::Int(i64::MIN)), Cell::Int(i64::MIN));
        assert_eq!(
            decode(&int, text("-9007199254740993")),
            Cell::Int(-9_007_199_254_740_993)
        );
    }

    #[test]
    fn unsigned_bigints_above_i64_max_keep_every_digit_as_decimal() {
        let unsigned =
            binary(ColumnType::MYSQL_TYPE_LONGLONG).with_flags(ColumnFlags::UNSIGNED_FLAG);

        assert_eq!(decode(&unsigned, Value::UInt(42)), Cell::Int(42));
        assert_eq!(
            decode(&unsigned, Value::UInt(u64::MAX)),
            Cell::Decimal("18446744073709551615".into())
        );
        assert_eq!(
            decode(&unsigned, text("18446744073709551615")),
            Cell::Decimal("18446744073709551615".into())
        );
    }

    #[test]
    fn unsigned_integer_columns_say_so_in_their_type_name() {
        let unsigned =
            binary(ColumnType::MYSQL_TYPE_LONGLONG).with_flags(ColumnFlags::UNSIGNED_FLAG);

        assert_eq!(decoder(&unsigned).type_name(), "bigint unsigned");
    }

    #[test]
    fn year_is_an_int() {
        let year = binary(ColumnType::MYSQL_TYPE_YEAR).with_flags(ColumnFlags::UNSIGNED_FLAG);

        assert_eq!(decode(&year, Value::UInt(2026)), Cell::Int(2026));
        assert_eq!(decode(&year, text("2026")), Cell::Int(2026));
    }

    #[test]
    fn bit_is_its_unsigned_number() {
        let bit = binary(ColumnType::MYSQL_TYPE_BIT);

        assert_eq!(decode(&bit, Value::Bytes(vec![0b101])), Cell::Int(5));
        assert_eq!(decode(&bit, Value::Bytes(vec![0x01, 0x00])), Cell::Int(256));
        assert_eq!(
            decode(&bit, Value::Bytes(vec![0xff; 8])),
            Cell::Decimal("18446744073709551615".into())
        );
    }

    #[test]
    fn decimals_keep_the_exact_server_text() {
        let decimal = binary(ColumnType::MYSQL_TYPE_NEWDECIMAL);

        assert_eq!(
            decode(&decimal, text("12345678901234567890.1230")),
            Cell::Decimal("12345678901234567890.1230".into())
        );
    }

    #[test]
    fn float_columns_show_the_shortest_f32_text() {
        let float = binary(ColumnType::MYSQL_TYPE_FLOAT);

        assert_eq!(decode(&float, Value::Float(0.1)), Cell::Float(0.1));
        assert_eq!(decode(&float, text("1.1")), Cell::Float(1.1));
    }

    #[test]
    fn doubles_are_floats() {
        let double = binary(ColumnType::MYSQL_TYPE_DOUBLE);

        assert_eq!(decode(&double, Value::Double(1.5)), Cell::Float(1.5));
        assert_eq!(decode(&double, text("-2.5e-10")), Cell::Float(-2.5e-10));
    }

    #[test]
    fn dates_are_iso_dates_in_both_protocols() {
        let date = binary(ColumnType::MYSQL_TYPE_DATE);

        assert_eq!(
            decode(&date, Value::Date(2026, 10, 21, 0, 0, 0, 0)),
            Cell::Date("2026-10-21".into())
        );
        assert_eq!(
            decode(&date, text("2026-10-21")),
            Cell::Date("2026-10-21".into())
        );
    }

    #[test]
    fn zero_dates_stay_text_without_panicking() {
        let date = binary(ColumnType::MYSQL_TYPE_DATE);
        let datetime = binary(ColumnType::MYSQL_TYPE_DATETIME);

        assert_eq!(
            decode(&date, Value::Date(0, 0, 0, 0, 0, 0, 0)),
            Cell::Text("0000-00-00".into())
        );
        assert_eq!(
            decode(&date, text("2026-10-00")),
            Cell::Text("2026-10-00".into())
        );
        assert_eq!(
            decode(&datetime, Value::Date(0, 0, 0, 0, 0, 0, 0)),
            Cell::Text("0000-00-00 00:00:00".into())
        );
        assert_eq!(
            decode(&datetime, text("0000-00-00 00:00:00")),
            Cell::Text("0000-00-00 00:00:00".into())
        );
    }

    #[test]
    fn datetimes_print_the_column_precision_with_an_iso_separator() {
        let datetime = binary(ColumnType::MYSQL_TYPE_DATETIME).with_decimals(3);

        assert_eq!(
            decode(&datetime, Value::Date(2026, 10, 21, 1, 56, 9, 500_000)),
            Cell::Timestamp("2026-10-21T01:56:09.500".into())
        );
        assert_eq!(
            decode(&datetime, text("2026-10-21 01:56:09.500")),
            Cell::Timestamp("2026-10-21T01:56:09.500".into())
        );
    }

    #[test]
    fn timestamps_carry_the_session_offset() {
        let timestamp = binary(ColumnType::MYSQL_TYPE_TIMESTAMP);

        assert_eq!(
            decode(&timestamp, Value::Date(2026, 10, 21, 4, 56, 9, 0)),
            Cell::TimestampTz("2026-10-21T04:56:09+00:00".into())
        );
        assert_eq!(
            decode_in(
                &timestamp.with_decimals(1),
                Value::Date(2026, 10, 21, 1, 56, 9, 500_000),
                &zone::resolve("-03:00", "UTC")
            ),
            Cell::TimestampTz("2026-10-21T01:56:09.5-03:00".into())
        );
    }

    #[test]
    fn timestamps_in_the_text_protocol_get_the_offset_too() {
        let timestamp = binary(ColumnType::MYSQL_TYPE_TIMESTAMP).with_decimals(3);

        assert_eq!(
            decode_in(
                &timestamp,
                text("2026-10-21 01:56:09.500"),
                &zone::resolve("+05:30", "UTC")
            ),
            Cell::TimestampTz("2026-10-21T01:56:09.500+05:30".into())
        );
    }

    #[test]
    fn timestamp_offsets_follow_daylight_saving_time_in_both_directions() {
        let timestamp = binary(ColumnType::MYSQL_TYPE_TIMESTAMP);
        let paris = zone::resolve("Europe/Paris", "UTC");

        assert_eq!(
            decode_in(&timestamp, Value::Date(2026, 3, 29, 1, 59, 59, 0), &paris),
            Cell::TimestampTz("2026-03-29T01:59:59+01:00".into())
        );
        assert_eq!(
            decode_in(&timestamp, Value::Date(2026, 3, 29, 3, 0, 0, 0), &paris),
            Cell::TimestampTz("2026-03-29T03:00:00+02:00".into())
        );
        assert_eq!(
            decode_in(&timestamp, Value::Date(2026, 10, 25, 1, 59, 59, 0), &paris),
            Cell::TimestampTz("2026-10-25T01:59:59+02:00".into())
        );
        assert_eq!(
            decode_in(&timestamp, Value::Date(2026, 10, 25, 3, 0, 0, 0), &paris),
            Cell::TimestampTz("2026-10-25T03:00:00+01:00".into())
        );
    }

    #[test]
    fn a_timestamp_in_the_repeated_hour_takes_the_first_occurrence() {
        let timestamp = binary(ColumnType::MYSQL_TYPE_TIMESTAMP);

        assert_eq!(
            decode_in(
                &timestamp,
                Value::Date(2026, 10, 25, 2, 30, 0, 0),
                &zone::resolve("Europe/Paris", "UTC")
            ),
            Cell::TimestampTz("2026-10-25T02:30:00+02:00".into())
        );
    }

    #[test]
    fn a_timestamp_without_a_known_session_offset_stays_without_one() {
        let timestamp = binary(ColumnType::MYSQL_TYPE_TIMESTAMP);

        assert_eq!(
            decode_in(
                &timestamp,
                Value::Date(2026, 10, 21, 4, 56, 9, 0),
                &zone::resolve("SYSTEM", "CEST")
            ),
            Cell::Timestamp("2026-10-21T04:56:09".into())
        );
    }

    #[test]
    fn datetimes_never_get_an_offset() {
        let datetime = binary(ColumnType::MYSQL_TYPE_DATETIME);

        assert_eq!(
            decode_in(
                &datetime,
                Value::Date(2026, 10, 21, 4, 56, 9, 0),
                &zone::resolve("-03:00", "UTC")
            ),
            Cell::Timestamp("2026-10-21T04:56:09".into())
        );
    }

    #[test]
    fn zero_timestamps_stay_text_without_panicking() {
        let timestamp = binary(ColumnType::MYSQL_TYPE_TIMESTAMP);

        assert_eq!(
            decode(&timestamp, text("0000-00-00 00:00:00")),
            Cell::Text("0000-00-00 00:00:00".into())
        );
        assert_eq!(
            decode(&timestamp, Value::Date(0, 0, 0, 0, 0, 0, 0)),
            Cell::Text("0000-00-00 00:00:00".into())
        );
    }

    #[test]
    fn an_unknown_precision_prints_the_microseconds_without_trailing_zeros() {
        let computed = binary(ColumnType::MYSQL_TYPE_DATETIME).with_decimals(31);

        assert_eq!(
            decode(&computed, Value::Date(2026, 10, 21, 1, 56, 9, 120_000)),
            Cell::Timestamp("2026-10-21T01:56:09.12".into())
        );
    }

    #[test]
    fn times_can_be_negative_and_longer_than_a_day() {
        let time = binary(ColumnType::MYSQL_TYPE_TIME);

        assert_eq!(
            decode(&time, Value::Time(true, 34, 22, 59, 59, 0)),
            Cell::Time("-838:59:59".into())
        );
        assert_eq!(
            decode(&time, text("-838:59:59")),
            Cell::Time("-838:59:59".into())
        );
    }

    #[test]
    fn times_print_the_column_precision() {
        let time = binary(ColumnType::MYSQL_TYPE_TIME).with_decimals(6);

        assert_eq!(
            decode(&time, Value::Time(false, 0, 1, 56, 9, 500_000)),
            Cell::Time("01:56:09.500000".into())
        );
    }

    #[test]
    fn json_keeps_the_server_text_even_with_the_binary_charset() {
        let json = binary(ColumnType::MYSQL_TYPE_JSON);

        assert_eq!(
            decode(&json, text(r#"{"a": 12345678901234567890}"#)),
            Cell::Json(r#"{"a": 12345678901234567890}"#.into())
        );
    }

    #[test]
    fn text_columns_are_text_and_binary_columns_are_bytes() {
        for column_type in [
            ColumnType::MYSQL_TYPE_VAR_STRING,
            ColumnType::MYSQL_TYPE_STRING,
            ColumnType::MYSQL_TYPE_BLOB,
        ] {
            assert_eq!(
                decode(&column(column_type), text("añ")),
                Cell::Text("añ".into())
            );
            assert_eq!(
                decode(&binary(column_type), Value::Bytes(vec![0x00, 0xff])),
                Cell::Bytes(vec![0x00, 0xff])
            );
        }
    }

    #[test]
    fn a_bin_collation_is_still_text() {
        let column = column(ColumnType::MYSQL_TYPE_VAR_STRING).with_flags(ColumnFlags::BINARY_FLAG);

        assert_eq!(decode(&column, text("x")), Cell::Text("x".into()));
        assert_eq!(decoder(&column).type_name(), "varchar");
    }

    #[test]
    fn enums_and_sets_are_text() {
        let enumeration = column(ColumnType::MYSQL_TYPE_STRING).with_flags(ColumnFlags::ENUM_FLAG);
        let set = column(ColumnType::MYSQL_TYPE_STRING).with_flags(ColumnFlags::SET_FLAG);

        assert_eq!(decode(&enumeration, text("b")), Cell::Text("b".into()));
        assert_eq!(decode(&set, text("a,b")), Cell::Text("a,b".into()));
        assert_eq!(
            CellDecoder::for_column(
                &enumeration,
                &Arc::new(zone::resolve("SYSTEM", "UTC")),
                &Arc::default(),
            )
            .type_name(),
            "enum"
        );
    }

    #[test]
    fn text_that_is_not_utf8_is_kept_as_bytes() {
        assert_eq!(
            decode(
                &column(ColumnType::MYSQL_TYPE_VAR_STRING),
                Value::Bytes(vec![0xff])
            ),
            Cell::Bytes(vec![0xff])
        );
    }

    #[test]
    fn geometry_is_other_with_wkt_text() {
        let mut point = vec![0, 0, 0, 0, 1, 1, 0, 0, 0];
        point.extend(10.0_f64.to_le_bytes());
        point.extend(20.0_f64.to_le_bytes());
        assert_eq!(
            decode(
                &binary(ColumnType::MYSQL_TYPE_GEOMETRY),
                Value::Bytes(point)
            ),
            Cell::Other {
                type_name: "geometry".into(),
                text: "POINT(10 20)".into(),
            }
        );
    }

    #[test]
    fn a_geometry_that_cannot_be_read_stays_hex() {
        assert_eq!(
            decode(
                &binary(ColumnType::MYSQL_TYPE_GEOMETRY),
                Value::Bytes(vec![0x00, 0xe6])
            ),
            Cell::Other {
                type_name: "geometry".into(),
                text: "0x00e6".into(),
            }
        );
    }

    #[test]
    fn an_unexpected_value_for_the_type_becomes_other_instead_of_failing() {
        assert_eq!(
            decode(&binary(ColumnType::MYSQL_TYPE_DATE), Value::Int(3)),
            Cell::Other {
                type_name: "date".into(),
                text: "3".into(),
            }
        );
    }
}
