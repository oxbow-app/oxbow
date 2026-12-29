//! Data search on MySQL and MariaDB. `LIKE` follows the column's collation, which may be case sensitive
//! (`utf8mb4_bin`), so Contains compares lower-cased text.

use super::dialect::{ColumnKind, SearchDialect};

pub(super) struct MySqlSearch;

impl SearchDialect for MySqlSearch {
    /// `type_name` is `COLUMN_TYPE`: `varchar(255)`, `int(11) unsigned`, `enum('a','b')`.
    fn column_kind(&self, type_name: &str) -> ColumnKind {
        let lower = type_name.to_ascii_lowercase();
        let base = lower
            .split(|c: char| c == '(' || c.is_whitespace())
            .next()
            .unwrap_or_default();
        match base {
            "char" | "varchar" | "tinytext" | "text" | "mediumtext" | "longtext" | "enum"
            | "set" => ColumnKind::Text,
            "tinyint" | "smallint" | "mediumint" | "int" | "integer" | "bigint" | "decimal"
            | "numeric" | "float" | "double" | "real" => ColumnKind::Number,
            // MariaDB 10.7 and later; MySQL keeps UUIDs in `char(36)`, which is text.
            "uuid" => ColumnKind::Uuid,
            _ => ColumnKind::Other,
        }
    }

    fn as_text(&self, column: &str) -> String {
        format!("CAST({column} AS CHAR)")
    }

    fn contains(&self, text: &str, pattern: &str) -> String {
        format!("LOWER({text}) LIKE LOWER({pattern}) ESCAPE '!'")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MYSQL: MySqlSearch = MySqlSearch;

    #[test]
    fn the_kind_comes_from_the_base_type_without_length_or_attributes() {
        assert_eq!(MYSQL.column_kind("varchar(255)"), ColumnKind::Text);
        assert_eq!(MYSQL.column_kind("enum('a','b')"), ColumnKind::Text);
        assert_eq!(MYSQL.column_kind("int(11) unsigned"), ColumnKind::Number);
        assert_eq!(MYSQL.column_kind("decimal(10,2)"), ColumnKind::Number);
    }

    #[test]
    fn binary_and_json_columns_are_not_searched() {
        assert_eq!(MYSQL.column_kind("varbinary(16)"), ColumnKind::Other);
        assert_eq!(MYSQL.column_kind("blob"), ColumnKind::Other);
        assert_eq!(MYSQL.column_kind("json"), ColumnKind::Other);
    }

    #[test]
    fn a_mariadb_uuid_column_has_its_own_kind() {
        assert_eq!(MYSQL.column_kind("uuid"), ColumnKind::Uuid);
    }
}
