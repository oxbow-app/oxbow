//! The SQL a data search writes that differs per engine. One implementation per engine, put together with
//! the rest of each engine's dialect in [`crate::dialects`].

use super::mysql::MySqlSearch;
use super::postgres::PostgresSearch;
use super::sqlite::SqliteSearch;

/// How a search treats a column, from its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColumnKind {
    /// Characters: always searched.
    Text,
    /// Integers and decimals: searched when the user asks for numbers.
    Number,
    /// A UUID type of its own: searched when the user asks for UUIDs.
    Uuid,
    /// Anything else (dates, binary, JSON, arrays, ...): never searched.
    Other,
}

pub(crate) trait SearchDialect: Sync {
    /// What a column of type `type_name` (as the engine's catalog names it) holds.
    fn column_kind(&self, type_name: &str) -> ColumnKind;

    /// `column` (already quoted) read as text, for Contains on a number or a UUID.
    fn as_text(&self, column: &str) -> String;

    /// A condition that holds when `text`, an expression of text, contains `pattern` ignoring case.
    /// `pattern` is a `LIKE` literal already quoted, with `!` as its escape character.
    fn contains(&self, text: &str, pattern: &str) -> String;
}

pub(crate) const POSTGRES_SEARCH: &dyn SearchDialect = &PostgresSearch;
/// MySQL and MariaDB search the same way.
pub(crate) const MYSQL_SEARCH: &dyn SearchDialect = &MySqlSearch;
pub(crate) const SQLITE_SEARCH: &dyn SearchDialect = &SqliteSearch;
