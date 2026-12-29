use super::{ColumnProfile, ValueKind};

/// How each engine names the column type a new table gets for an imported column. Supporting a new engine
/// means a new implementation and its place in [`crate::dialects`].
pub trait ImportDialect: Sync {
    /// The SQL type for a column whose values match `profile`, as the user would write it.
    fn column_type(&self, profile: &ColumnProfile) -> String;

    /// The types offered for a new table's column, besides the suggested one, as the user would write them.
    fn type_choices(&self) -> &'static [&'static str];

    /// Whether `CREATE TABLE` can run inside the import's transaction and be rolled back with it. When it
    /// cannot (MySQL commits it on its own), a failed import drops the table it created.
    fn transactional_ddl(&self) -> bool;

    /// Whether a column of `type_name` (as `columns()` reports it) holds booleans that the engine does not
    /// read from the text `true`/`false`, so those values are sent as booleans.
    fn needs_boolean_values(&self, type_name: &str) -> bool;
}

struct PostgresImport;
struct MySqlImport;
struct SqliteImport;

/// MySQL's `DECIMAL` limits: 65 digits, 30 of them after the point.
const MYSQL_MAX_PRECISION: u32 = 65;
const MYSQL_MAX_SCALE: u32 = 30;
/// The longest text a `VARCHAR(255)` holds; longer text goes to a `TEXT` type.
const MYSQL_VARCHAR: usize = 255;

impl ImportDialect for PostgresImport {
    /// `numeric` and `text` without a limit: PostgreSQL stores them as compactly as limited ones.
    fn column_type(&self, profile: &ColumnProfile) -> String {
        let name = match profile.kind() {
            ValueKind::Integer => "integer",
            ValueKind::BigInteger => "bigint",
            ValueKind::Decimal => "numeric",
            ValueKind::Float => "double precision",
            ValueKind::Boolean => "boolean",
            ValueKind::Date => "date",
            ValueKind::Time => "time",
            ValueKind::Timestamp => "timestamp",
            ValueKind::TimestampTz => "timestamptz",
            ValueKind::Json => "jsonb",
            ValueKind::Text => "text",
        };
        name.to_owned()
    }

    fn type_choices(&self) -> &'static [&'static str] {
        &[
            "text",
            "varchar(255)",
            "integer",
            "bigint",
            "numeric",
            "double precision",
            "boolean",
            "date",
            "time",
            "timestamp",
            "timestamptz",
            "jsonb",
            "uuid",
        ]
    }

    fn transactional_ddl(&self) -> bool {
        true
    }

    /// `boolean` parses `true` and `false` itself.
    fn needs_boolean_values(&self, _type_name: &str) -> bool {
        false
    }
}

impl ImportDialect for MySqlImport {
    /// `DECIMAL` sized to the digits seen (MySQL's default, `DECIMAL(10,0)`, would drop the fraction), and
    /// times with the fractions of a second seen (MySQL's default drops them).
    fn column_type(&self, profile: &ColumnProfile) -> String {
        match profile.kind() {
            ValueKind::Integer => "int".to_owned(),
            ValueKind::BigInteger => "bigint".to_owned(),
            ValueKind::Decimal => decimal_type(profile),
            ValueKind::Float => "double".to_owned(),
            ValueKind::Boolean => "boolean".to_owned(),
            ValueKind::Date => "date".to_owned(),
            ValueKind::Time => with_fraction("time", profile),
            // MySQL has no type with an offset: it converts the value to the session's zone.
            ValueKind::Timestamp | ValueKind::TimestampTz => with_fraction("datetime", profile),
            ValueKind::Json => "json".to_owned(),
            ValueKind::Text => text_type(profile.max_length).to_owned(),
        }
    }

    fn type_choices(&self) -> &'static [&'static str] {
        &[
            "varchar(255)",
            "text",
            "int",
            "bigint",
            "decimal(10,2)",
            "double",
            "boolean",
            "date",
            "time",
            "datetime",
            "json",
        ]
    }

    fn transactional_ddl(&self) -> bool {
        false
    }

    /// `BOOLEAN` is `TINYINT(1)`, which reads the text `'true'` as 0. Also a typed `BOOLEAN` in a new table,
    /// before MySQL renames it.
    fn needs_boolean_values(&self, type_name: &str) -> bool {
        let type_name = type_name.trim().to_ascii_lowercase();
        matches!(
            type_name.as_str(),
            "tinyint(1)" | "boolean" | "bool" | "bit(1)"
        )
    }
}

impl ImportDialect for SqliteImport {
    /// Names that give each column the affinity that stores its values as they are, and that the driver
    /// reads back as the same kind of value.
    fn column_type(&self, profile: &ColumnProfile) -> String {
        let name = match profile.kind() {
            ValueKind::Integer | ValueKind::BigInteger => "INTEGER",
            ValueKind::Decimal => "NUMERIC",
            ValueKind::Float => "REAL",
            ValueKind::Boolean => "BOOLEAN",
            ValueKind::Date => "DATE",
            ValueKind::Time => "TIME",
            ValueKind::Timestamp | ValueKind::TimestampTz => "DATETIME",
            ValueKind::Json => "JSON",
            ValueKind::Text => "TEXT",
        };
        name.to_owned()
    }

    fn type_choices(&self) -> &'static [&'static str] {
        &[
            "TEXT", "INTEGER", "NUMERIC", "REAL", "BOOLEAN", "DATE", "TIME", "DATETIME", "JSON",
        ]
    }

    fn transactional_ddl(&self) -> bool {
        true
    }

    /// `BOOLEAN` has numeric affinity, which keeps the text `'true'` as text.
    fn needs_boolean_values(&self, type_name: &str) -> bool {
        let type_name = type_name.trim().to_ascii_lowercase();
        matches!(type_name.as_str(), "boolean" | "bool")
    }
}

fn decimal_type(profile: &ColumnProfile) -> String {
    let scale = profile.scale;
    let precision = (profile.integer_digits + scale).max(1);
    if precision > MYSQL_MAX_PRECISION || scale > MYSQL_MAX_SCALE {
        return "double".to_owned();
    }
    format!("decimal({precision},{scale})")
}

fn with_fraction(name: &str, profile: &ColumnProfile) -> String {
    match profile.fractional_seconds.min(6) {
        0 => name.to_owned(),
        digits => format!("{name}({digits})"),
    }
}

/// The smallest type that holds `max_length` characters: `TEXT` up to 65,535 bytes, which in utf8mb4 is
/// 16,383 characters for sure; `MEDIUMTEXT` and `LONGTEXT` beyond.
fn text_type(max_length: usize) -> &'static str {
    match max_length {
        0..=MYSQL_VARCHAR => "varchar(255)",
        256..=16_383 => "text",
        16_384..=4_194_303 => "mediumtext",
        _ => "longtext",
    }
}

pub const POSTGRES_IMPORT: &dyn ImportDialect = &PostgresImport;
pub const MYSQL_IMPORT: &dyn ImportDialect = &MySqlImport;
pub const SQLITE_IMPORT: &dyn ImportDialect = &SqliteImport;

#[cfg(test)]
mod tests {
    use crate::domain::Cell;

    use super::*;

    fn profile(values: &[&str]) -> ColumnProfile {
        let mut profile = ColumnProfile::default();
        for value in values {
            profile.observe(&Cell::Text((*value).into()));
        }
        profile
    }

    fn postgres(values: &[&str]) -> String {
        POSTGRES_IMPORT.column_type(&profile(values))
    }

    fn mysql(values: &[&str]) -> String {
        MYSQL_IMPORT.column_type(&profile(values))
    }

    #[test]
    fn every_engine_offers_the_type_it_suggests_for_text() {
        for dialect in [POSTGRES_IMPORT, MYSQL_IMPORT, SQLITE_IMPORT] {
            let text = dialect.column_type(&profile(&["Ada"]));
            assert!(dialect.type_choices().contains(&text.as_str()), "{text}");
        }
    }

    #[test]
    fn postgres_names_each_kind() {
        assert_eq!(postgres(&["1"]), "integer");
        assert_eq!(postgres(&["19.99"]), "numeric");
        assert_eq!(postgres(&["2026-10-21T10:00:00Z"]), "timestamptz");
        assert_eq!(postgres(&["Ada"]), "text");
    }

    #[test]
    fn mysql_sizes_decimals_to_the_digits_seen() {
        assert_eq!(mysql(&["19.99", "1234.5"]), "decimal(6,2)");
        assert_eq!(mysql(&["0.123456789012345678901234567890123"]), "double");
    }

    #[test]
    fn mysql_keeps_fractions_of_a_second() {
        assert_eq!(mysql(&["2026-10-21 10:00:00"]), "datetime");
        assert_eq!(mysql(&["2026-10-21 10:00:00.125"]), "datetime(3)");
        assert_eq!(mysql(&["10:00:00.5"]), "time(1)");
    }

    #[test]
    fn only_mysql_needs_booleans_sent_as_booleans() {
        let mysql = MYSQL_IMPORT;
        assert!(mysql.needs_boolean_values("tinyint(1)"));
        assert!(mysql.needs_boolean_values("BOOLEAN"));
        assert!(!mysql.needs_boolean_values("tinyint(4)"));
        assert!(!POSTGRES_IMPORT.needs_boolean_values("bool"));
    }

    #[test]
    fn mysql_picks_the_text_type_by_length() {
        assert_eq!(mysql(&["Ada"]), "varchar(255)");
        assert_eq!(mysql(&[&"x".repeat(300)]), "text");
        assert_eq!(mysql(&[&"x".repeat(20_000)]), "mediumtext");
    }
}
