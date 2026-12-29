//! Data search on PostgreSQL: `ILIKE`, and `::text` for the other types.

use super::dialect::{ColumnKind, SearchDialect};

pub(super) struct PostgresSearch;

impl SearchDialect for PostgresSearch {
    /// `type_name` is `pg_type.typname`: `varchar`, `int4`, `_text` for an array of text.
    fn column_kind(&self, type_name: &str) -> ColumnKind {
        match type_name {
            "text" | "varchar" | "bpchar" | "char" | "name" | "citext" => ColumnKind::Text,
            "int2" | "int4" | "int8" | "numeric" | "float4" | "float8" => ColumnKind::Number,
            "uuid" => ColumnKind::Uuid,
            _ => ColumnKind::Other,
        }
    }

    fn as_text(&self, column: &str) -> String {
        format!("{column}::text")
    }

    fn contains(&self, text: &str, pattern: &str) -> String {
        format!("{text} ILIKE {pattern} ESCAPE '!'")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_types_are_text_and_arrays_are_not() {
        assert_eq!(PostgresSearch.column_kind("varchar"), ColumnKind::Text);
        assert_eq!(PostgresSearch.column_kind("bpchar"), ColumnKind::Text);
        assert_eq!(PostgresSearch.column_kind("_text"), ColumnKind::Other);
        assert_eq!(PostgresSearch.column_kind("jsonb"), ColumnKind::Other);
    }

    #[test]
    fn integers_and_decimals_are_numbers_and_uuid_has_its_own_kind() {
        assert_eq!(PostgresSearch.column_kind("int8"), ColumnKind::Number);
        assert_eq!(PostgresSearch.column_kind("numeric"), ColumnKind::Number);
        assert_eq!(PostgresSearch.column_kind("uuid"), ColumnKind::Uuid);
    }
}
