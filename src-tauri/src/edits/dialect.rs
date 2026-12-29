use crate::domain::Cell;

/// The SQL syntax differences the statement builders depend on.
/// Supporting a new engine means a new implementation and its place in [`crate::dialects`].
/// `Sync` because the dialects are stateless and shared as `&'static` references across tasks.
pub trait Dialect: Sync {
    /// Quotes an identifier, doubling any embedded quote character.
    fn quote_identifier(&self, name: &str) -> String;
    /// The placeholder for the parameter at `index`, counting from 1.
    fn placeholder(&self, index: usize) -> String;
    /// A string literal holding `text` exactly, for SQL written out as text (an export), where values
    /// cannot be parameters.
    fn string_literal(&self, text: &str) -> String;
    /// A literal of a binary value.
    fn bytes_literal(&self, bytes: &[u8]) -> String;
    /// An insert of one row with every column at its default, into the already quoted `table_sql`.
    fn insert_defaults(&self, table_sql: &str) -> String;
    /// How `cell` goes into a statement at `placeholder`: the SQL to write there and the parameter to bind.
    /// Most values are the placeholder itself; a type the server cannot take as a plain parameter is
    /// wrapped in the function that builds it.
    fn bind(&self, cell: &Cell, placeholder: String) -> (String, Cell) {
        (placeholder, cell.clone())
    }
    /// `literal`, written by [`string_literal`](Dialect::string_literal) or another literal method, as it
    /// goes into SQL that runs in the user's own session, whose settings Oxbow does not control.
    fn session_literal(&self, literal: String) -> String {
        literal
    }
}

struct PostgresDialect;
struct MySqlDialect;
struct SqliteDialect;

/// Lowercase hex digits of `bytes`.
fn hex_digits(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Dialect for PostgresDialect {
    fn quote_identifier(&self, name: &str) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }

    fn placeholder(&self, index: usize) -> String {
        format!("${index}")
    }

    /// Standard-conforming strings (the default since PostgreSQL 9.1): only the quote is doubled, and a
    /// backslash is a plain character.
    fn string_literal(&self, text: &str) -> String {
        format!("'{}'", text.replace('\'', "''"))
    }

    /// `bytea`'s hex input format, `'\x00ab'`.
    fn bytes_literal(&self, bytes: &[u8]) -> String {
        format!("'\\x{}'", hex_digits(bytes))
    }

    fn insert_defaults(&self, table_sql: &str) -> String {
        format!("INSERT INTO {table_sql} DEFAULT VALUES")
    }

    /// A text with a backslash goes as `E'...'`: a plain `'...'` would let `\'` end the string on a server
    /// with `standard_conforming_strings` off.
    fn session_literal(&self, literal: String) -> String {
        if literal.starts_with('\'') && literal.contains('\\') {
            format!("E{}", literal.replace('\\', "\\\\"))
        } else {
            literal
        }
    }
}

impl Dialect for MySqlDialect {
    fn quote_identifier(&self, name: &str) -> String {
        format!("`{}`", name.replace('`', "``"))
    }

    fn placeholder(&self, _index: usize) -> String {
        "?".to_owned()
    }

    /// MySQL reads backslash escapes in strings by default (unless `NO_BACKSLASH_ESCAPES`), so a backslash
    /// is doubled too, and NUL is written `\0` so no tool cuts the string there.
    fn string_literal(&self, text: &str) -> String {
        let mut literal = String::with_capacity(text.len() + 2);
        literal.push('\'');
        for c in text.chars() {
            match c {
                '\'' => literal.push_str("''"),
                '\\' => literal.push_str("\\\\"),
                '\0' => literal.push_str("\\0"),
                c => literal.push(c),
            }
        }
        literal.push('\'');
        literal
    }

    /// A hex literal, `X'00ab'`.
    fn bytes_literal(&self, bytes: &[u8]) -> String {
        format!("X'{}'", hex_digits(bytes))
    }

    /// MySQL has no `DEFAULT VALUES`; an empty column list does the same.
    fn insert_defaults(&self, table_sql: &str) -> String {
        format!("INSERT INTO {table_sql} () VALUES ()")
    }

    /// A geometry arrives as the WKT the driver shows (`SRID=4326;POINT(10 20)`), which MySQL does not take
    /// as a parameter: it is bound as text through `ST_GeomFromText`, with the SRID written as a number.
    fn bind(&self, cell: &Cell, placeholder: String) -> (String, Cell) {
        let Cell::Other { type_name, text } = cell else {
            return (placeholder, cell.clone());
        };
        if type_name != "geometry" {
            return (placeholder, cell.clone());
        }
        let (srid, wkt) = split_srid(text);
        let sql = match srid {
            Some(srid) => format!("ST_GeomFromText({placeholder}, {srid})"),
            None => format!("ST_GeomFromText({placeholder})"),
        };
        (sql, Cell::Text(wkt.to_owned()))
    }
}

impl Dialect for SqliteDialect {
    fn quote_identifier(&self, name: &str) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }

    fn placeholder(&self, index: usize) -> String {
        format!("?{index}")
    }

    /// Only the quote is special; a backslash is a plain character.
    fn string_literal(&self, text: &str) -> String {
        format!("'{}'", text.replace('\'', "''"))
    }

    fn bytes_literal(&self, bytes: &[u8]) -> String {
        format!("X'{}'", hex_digits(bytes))
    }

    fn insert_defaults(&self, table_sql: &str) -> String {
        format!("INSERT INTO {table_sql} DEFAULT VALUES")
    }
}

/// The SRID of EWKT text (`SRID=4326;POINT(…)`) and the WKT after it; no SRID when the prefix is missing
/// or not a number, and then the text is passed on whole.
fn split_srid(text: &str) -> (Option<u32>, &str) {
    let trimmed = text.trim_start();
    let Some((prefix, wkt)) = trimmed.split_once(';') else {
        return (None, text);
    };
    let Some(number) = prefix
        .get(..5)
        .filter(|head| head.eq_ignore_ascii_case("SRID="))
        .and_then(|_| prefix[5..].trim().parse::<u32>().ok())
    else {
        return (None, text);
    };
    (Some(number), wkt.trim_start())
}

pub const POSTGRES_STATEMENTS: &dyn Dialect = &PostgresDialect;
/// MySQL and MariaDB write the same statements.
pub const MYSQL_STATEMENTS: &dyn Dialect = &MySqlDialect;
pub const SQLITE_STATEMENTS: &dyn Dialect = &SqliteDialect;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postgres_doubles_quotes_and_keeps_backslashes() {
        let literal = POSTGRES_STATEMENTS.string_literal(r"it's a \ path");

        assert_eq!(literal, r"'it''s a \ path'");
    }

    #[test]
    fn mysql_doubles_quotes_and_escapes_backslashes_and_nul() {
        let literal = MYSQL_STATEMENTS.string_literal("it's a \\ path\0");

        assert_eq!(literal, r"'it''s a \\ path\0'");
    }

    #[test]
    fn postgres_bytes_use_the_bytea_hex_format() {
        let literal = POSTGRES_STATEMENTS.bytes_literal(&[0x00, 0xab]);

        assert_eq!(literal, r"'\x00ab'");
    }

    fn geometry(text: &str) -> Cell {
        Cell::Other {
            type_name: "geometry".into(),
            text: text.into(),
        }
    }

    #[test]
    fn mysql_binds_a_geometry_as_wkt_text_through_st_geomfromtext() {
        assert_eq!(
            MySqlDialect.bind(&geometry("SRID=4326;POINT(10 20)"), "?".into()),
            (
                "ST_GeomFromText(?, 4326)".to_owned(),
                Cell::Text("POINT(10 20)".into())
            )
        );
        assert_eq!(
            MySqlDialect.bind(&geometry("POINT(1 2)"), "?".into()),
            (
                "ST_GeomFromText(?)".to_owned(),
                Cell::Text("POINT(1 2)".into())
            )
        );
    }

    #[test]
    fn an_srid_that_is_not_a_number_stays_in_the_text_for_the_server_to_refuse() {
        let (sql, param) = MySqlDialect.bind(&geometry("SRID=4326) OR 1=1;POINT(1 2)"), "?".into());
        assert_eq!(sql, "ST_GeomFromText(?)");
        assert_eq!(param, Cell::Text("SRID=4326) OR 1=1;POINT(1 2)".into()));
    }

    #[test]
    fn other_values_and_postgres_bind_as_the_placeholder() {
        let text = Cell::Text("x".into());
        assert_eq!(
            MySqlDialect.bind(&text, "?".into()),
            ("?".into(), text.clone())
        );
        let vector = Cell::Other {
            type_name: "vector".into(),
            text: "[1]".into(),
        };
        assert_eq!(
            MySqlDialect.bind(&vector, "?".into()),
            ("?".into(), vector.clone())
        );
        assert_eq!(
            PostgresDialect.bind(&geometry("POINT(1 2)"), "$1".into()),
            ("$1".into(), geometry("POINT(1 2)"))
        );
    }

    #[test]
    fn mysql_bytes_use_a_hex_literal() {
        let literal = MYSQL_STATEMENTS.bytes_literal(&[0x00, 0xab]);

        assert_eq!(literal, "X'00ab'");
    }
}
