//! The condition that finds a value in a table's columns. The same text is counted on the search's own
//! connection and handed to the table's tab as its filter, so the tab shows exactly the rows counted.
//!
//! The value is written as a literal (escaped the way the tab's filter needs it) rather than bound: the tab
//! runs a filter as text in the user's own session. Number and UUID values are only written after checking
//! they are one, so nothing the user types can reach the SQL unquoted.

use crate::dialects::{EngineDialect, engine_dialect};
use crate::domain::{Cell, ColumnMeta, EngineKind};
use crate::edits::filter_literal;

use super::dialect::ColumnKind;
use super::types::{MatchMode, SearchOptions};

/// The escape character of every `LIKE` pattern the search writes: not a backslash, which some engines
/// also treat as a string escape.
const LIKE_ESCAPE: char = '!';

/// `"name" ILIKE '%ann%' ESCAPE '!' OR "email" ILIKE ...` over the columns of `columns` the options search;
/// `None` when no column can hold the value (a table of numbers when numbers are off).
pub fn match_condition(
    engine: EngineKind,
    columns: &[ColumnMeta],
    options: &SearchOptions,
) -> Option<String> {
    let dialect = engine_dialect(engine);
    let terms: Vec<String> = columns
        .iter()
        .filter_map(|column| column_term(dialect, column, options))
        .collect();
    if terms.is_empty() {
        return None;
    }
    Some(terms.join(" OR "))
}

/// The term for one column, or `None` when the column cannot hold the value.
fn column_term(
    dialect: &EngineDialect,
    column: &ColumnMeta,
    options: &SearchOptions,
) -> Option<String> {
    let value = options.value.as_str();
    if value.is_empty() {
        return None;
    }
    let quoted = dialect.statements.quote_identifier(&column.name);
    let kind = dialect.search.column_kind(&column.type_name);
    let exact = options.mode == MatchMode::Exact;
    match kind {
        ColumnKind::Text if exact => Some(format!("{quoted} = {}", text_literal(dialect, value))),
        ColumnKind::Text => Some(contains(dialect, &quoted, value)),
        ColumnKind::Number if !options.numbers => None,
        ColumnKind::Number if exact => is_number(value).then(|| format!("{quoted} = {value}")),
        ColumnKind::Number => is_part_of_number(value)
            .then(|| contains(dialect, &dialect.search.as_text(&quoted), value)),
        ColumnKind::Uuid if !options.uuids => None,
        ColumnKind::Uuid if exact => {
            is_uuid(value).then(|| format!("{quoted} = {}", text_literal(dialect, value)))
        }
        ColumnKind::Uuid => is_part_of_uuid(value)
            .then(|| contains(dialect, &dialect.search.as_text(&quoted), value)),
        ColumnKind::Other => None,
    }
}

fn contains(dialect: &EngineDialect, text: &str, value: &str) -> String {
    let pattern = format!("%{}%", escape_like(value));
    dialect
        .search
        .contains(text, &text_literal(dialect, &pattern))
}

fn text_literal(dialect: &EngineDialect, text: &str) -> String {
    filter_literal(dialect.statements, &Cell::Text(text.to_owned()))
}

/// `value` with `LIKE`'s wildcards and the escape character escaped, so they match themselves.
fn escape_like(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        if matches!(character, '%' | '_') || character == LIKE_ESCAPE {
            escaped.push(LIKE_ESCAPE);
        }
        escaped.push(character);
    }
    escaped
}

/// A plain decimal number: an optional minus, digits, and optionally a point and more digits.
fn is_number(value: &str) -> bool {
    let unsigned = value.strip_prefix('-').unwrap_or(value);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, "0"));
    let digits = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
    digits(whole) && digits(fraction)
}

/// Something a number written out as text could contain.
fn is_part_of_number(value: &str) -> bool {
    value.chars().any(|c| c.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-'))
}

/// A UUID in its usual form, `8-4-4-4-12` hexadecimal digits.
fn is_uuid(value: &str) -> bool {
    const GROUPS: [usize; 5] = [8, 4, 4, 4, 12];
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == GROUPS.len()
        && parts.iter().zip(GROUPS).all(|(part, length)| {
            part.len() == length && part.chars().all(|c| c.is_ascii_hexdigit())
        })
}

/// Something a UUID written out as text could contain.
fn is_part_of_uuid(value: &str) -> bool {
    value.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str, type_name: &str) -> ColumnMeta {
        ColumnMeta {
            name: name.into(),
            type_name: type_name.into(),
            nullable: Some(true),
            is_primary_key: false,
            source: None,
        }
    }

    fn options(value: &str, mode: MatchMode) -> SearchOptions {
        SearchOptions {
            value: value.into(),
            mode,
            numbers: true,
            uuids: true,
        }
    }

    #[test]
    fn contains_on_postgres_uses_ilike_on_text_and_casts_the_rest() {
        let columns = [
            column("name", "varchar"),
            column("total", "numeric"),
            column("id", "uuid"),
        ];

        let condition = match_condition(
            EngineKind::Postgres,
            &columns,
            &options("12", MatchMode::Contains),
        );

        assert_eq!(
            condition.as_deref(),
            Some(
                "\"name\" ILIKE '%12%' ESCAPE '!' OR \"total\"::text ILIKE '%12%' ESCAPE '!' \
                 OR \"id\"::text ILIKE '%12%' ESCAPE '!'"
            )
        );
    }

    #[test]
    fn exact_compares_text_numbers_and_uuids_by_equality() {
        let columns = [column("code", "text"), column("qty", "int4")];

        let condition = match_condition(
            EngineKind::Postgres,
            &columns,
            &options("-4.5", MatchMode::Exact),
        );

        assert_eq!(
            condition.as_deref(),
            Some("\"code\" = '-4.5' OR \"qty\" = -4.5")
        );
    }

    #[test]
    fn a_value_that_is_no_number_leaves_number_and_uuid_columns_out() {
        let columns = [
            column("name", "text"),
            column("qty", "int4"),
            column("id", "uuid"),
        ];

        let exact = match_condition(
            EngineKind::Postgres,
            &columns,
            &options("1; drop table x", MatchMode::Exact),
        );
        let contains = match_condition(
            EngineKind::Postgres,
            &columns,
            &options("ann", MatchMode::Contains),
        );

        assert_eq!(exact.as_deref(), Some("\"name\" = '1; drop table x'"));
        assert_eq!(
            contains.as_deref(),
            Some("\"name\" ILIKE '%ann%' ESCAPE '!'")
        );
    }

    #[test]
    fn number_and_uuid_columns_are_searched_only_when_asked() {
        let columns = [column("qty", "int4"), column("id", "uuid")];
        let off = SearchOptions {
            numbers: false,
            uuids: false,
            ..options("1", MatchMode::Contains)
        };

        assert_eq!(match_condition(EngineKind::Postgres, &columns, &off), None);
    }

    #[test]
    fn an_exact_uuid_must_be_a_whole_uuid() {
        let columns = [column("id", "uuid")];
        let uuid = "6f1c2a4e-0b7d-4c55-9a51-2f1e8d3c7b90";

        let whole = match_condition(
            EngineKind::Postgres,
            &columns,
            &options(uuid, MatchMode::Exact),
        );
        let part = match_condition(
            EngineKind::Postgres,
            &columns,
            &options("6f1c2a4e", MatchMode::Exact),
        );

        assert_eq!(whole, Some(format!("\"id\" = '{uuid}'")));
        assert_eq!(part, None);
    }

    #[test]
    fn wildcards_and_quotes_in_the_value_match_themselves() {
        let columns = [column("note", "text")];

        let condition = match_condition(
            EngineKind::Postgres,
            &columns,
            &options("50%_off!'s", MatchMode::Contains),
        );

        assert_eq!(
            condition.as_deref(),
            Some("\"note\" ILIKE '%50!%!_off!!''s%' ESCAPE '!'")
        );
    }

    #[test]
    fn a_backslash_on_postgres_goes_in_an_escape_string() {
        let columns = [column("path", "text")];

        let condition = match_condition(
            EngineKind::Postgres,
            &columns,
            &options("C:\\temp", MatchMode::Exact),
        );

        assert_eq!(condition.as_deref(), Some("\"path\" = E'C:\\\\temp'"));
    }

    #[test]
    fn mysql_lowers_both_sides_and_quotes_with_backticks() {
        let columns = [column("name", "varchar(80)"), column("qty", "int(11)")];

        let condition = match_condition(
            EngineKind::MySql,
            &columns,
            &options("Ann", MatchMode::Contains),
        );

        assert_eq!(
            condition.as_deref(),
            Some("LOWER(`name`) LIKE LOWER('%Ann%') ESCAPE '!'")
        );
    }

    #[test]
    fn mysql_escapes_backslashes_in_the_value() {
        let columns = [column("path", "text")];

        let condition = match_condition(
            EngineKind::MariaDb,
            &columns,
            &options("a\\b", MatchMode::Exact),
        );

        assert_eq!(condition.as_deref(), Some("`path` = 'a\\\\b'"));
    }

    #[test]
    fn sqlite_uses_like_and_casts_numbers_to_text() {
        let columns = [column("name", "TEXT"), column("qty", "INTEGER")];

        let condition = match_condition(
            EngineKind::Sqlite,
            &columns,
            &options("7", MatchMode::Contains),
        );

        assert_eq!(
            condition.as_deref(),
            Some("\"name\" LIKE '%7%' ESCAPE '!' OR CAST(\"qty\" AS TEXT) LIKE '%7%' ESCAPE '!'")
        );
    }

    #[test]
    fn an_empty_value_finds_nothing_to_search() {
        let columns = [column("name", "text")];

        let condition = match_condition(
            EngineKind::Postgres,
            &columns,
            &options("", MatchMode::Contains),
        );

        assert_eq!(condition, None);
    }
}
