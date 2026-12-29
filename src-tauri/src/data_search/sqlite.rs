//! Data search on SQLite, where a column's declared type only suggests what it holds (its affinity).
//! `LIKE` already ignores the case of ASCII letters.

use super::dialect::{ColumnKind, SearchDialect};

pub(super) struct SqliteSearch;

impl SearchDialect for SqliteSearch {
    /// SQLite's affinity rules, in their order: `INT` is an integer, `CHAR`, `CLOB` and `TEXT` are text,
    /// `BLOB` is binary, `REAL`, `FLOA` and `DOUB` are numbers. A column without a type can hold anything and
    /// a declared `UUID` holds text, so both are searched as text.
    fn column_kind(&self, type_name: &str) -> ColumnKind {
        let upper = type_name.to_ascii_uppercase();
        let has = |part: &str| upper.contains(part);
        if has("INT") {
            return ColumnKind::Number;
        }
        if upper.trim().is_empty() || has("CHAR") || has("CLOB") || has("TEXT") || has("UUID") {
            return ColumnKind::Text;
        }
        if has("BLOB") {
            return ColumnKind::Other;
        }
        if has("REAL") || has("FLOA") || has("DOUB") || has("NUMERIC") || has("DECIMAL") {
            return ColumnKind::Number;
        }
        ColumnKind::Other
    }

    fn as_text(&self, column: &str) -> String {
        format!("CAST({column} AS TEXT)")
    }

    fn contains(&self, text: &str, pattern: &str) -> String {
        format!("{text} LIKE {pattern} ESCAPE '!'")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declared_types_follow_the_affinity_rules() {
        assert_eq!(SqliteSearch.column_kind("INTEGER"), ColumnKind::Number);
        assert_eq!(SqliteSearch.column_kind("VARCHAR(40)"), ColumnKind::Text);
        assert_eq!(
            SqliteSearch.column_kind("double precision"),
            ColumnKind::Number
        );
        assert_eq!(SqliteSearch.column_kind("BLOB"), ColumnKind::Other);
        assert_eq!(SqliteSearch.column_kind("DATETIME"), ColumnKind::Other);
    }

    #[test]
    fn untyped_and_uuid_columns_are_searched_as_text() {
        assert_eq!(SqliteSearch.column_kind(""), ColumnKind::Text);
        assert_eq!(SqliteSearch.column_kind("UUID"), ColumnKind::Text);
    }
}
