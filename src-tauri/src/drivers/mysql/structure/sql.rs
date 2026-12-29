//! The catalog queries behind `table_structure`. Every `information_schema` query takes the database and
//! table as parameters (`?`, in that order). `SHOW CREATE` cannot take parameters, so its identifiers are
//! quoted with backticks instead (see `show_create_sql`).

use crate::domain::EngineKind;

pub(super) const RELATION_SQL: &str = r"
SELECT TABLE_TYPE, TABLE_COMMENT
FROM information_schema.TABLES
WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?
";

/// `GENERATION_EXPRESSION` is empty on MySQL for a column that is not generated, and NULL on MariaDB.
pub(super) const COLUMNS_SQL: &str = r"
SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE = 'YES', COLUMN_DEFAULT, EXTRA, COALESCE(GENERATION_EXPRESSION, ''),
       COLUMN_COMMENT, DATA_TYPE, COLLATION_NAME
FROM information_schema.COLUMNS
WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?
ORDER BY ORDINAL_POSITION
";

/// One row per index key part, in key order. `EXPRESSION` is set (and `COLUMN_NAME` NULL) for a functional
/// key part; `COLLATION` is `D` for a descending one; `SUB_PART` is a prefix length.
const INDEXES_SQL: &str = r"
SELECT INDEX_NAME, COLUMN_NAME, {expression}, NON_UNIQUE, INDEX_TYPE, COLLATION, SUB_PART
FROM information_schema.STATISTICS
WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?
ORDER BY INDEX_NAME, SEQ_IN_INDEX
";

/// What the `STATISTICS` query selects as the functional key part: MariaDB has no functional indexes and no
/// such column, so it answers `NULL` there.
pub(super) fn expression_column(engine: EngineKind) -> &'static str {
    match engine {
        EngineKind::MariaDb => "NULL AS EXPRESSION",
        _ => "EXPRESSION",
    }
}

pub(super) fn indexes_sql(engine: EngineKind) -> String {
    INDEXES_SQL.replace("{expression}", expression_column(engine))
}

pub(super) const CHECKS_SQL: &str = r"
SELECT cc.CONSTRAINT_NAME, cc.CHECK_CLAUSE
FROM information_schema.TABLE_CONSTRAINTS tc
JOIN information_schema.CHECK_CONSTRAINTS cc
  ON cc.CONSTRAINT_SCHEMA = tc.CONSTRAINT_SCHEMA AND cc.CONSTRAINT_NAME = tc.CONSTRAINT_NAME
WHERE tc.TABLE_SCHEMA = ? AND tc.TABLE_NAME = ? AND tc.CONSTRAINT_TYPE = 'CHECK'
ORDER BY cc.CONSTRAINT_NAME
";

/// The key columns of every foreign key; `FOREIGN_KEYS_SQL` and `REFERENCED_BY_SQL` add the filter.
macro_rules! foreign_key_sql {
    ($filter:literal) => {
        concat!(
            r"
SELECT k.CONSTRAINT_NAME, k.TABLE_SCHEMA, k.TABLE_NAME, k.COLUMN_NAME,
       k.REFERENCED_TABLE_SCHEMA, k.REFERENCED_TABLE_NAME, k.REFERENCED_COLUMN_NAME,
       r.UPDATE_RULE, r.DELETE_RULE
FROM information_schema.KEY_COLUMN_USAGE k
JOIN information_schema.REFERENTIAL_CONSTRAINTS r
  ON r.CONSTRAINT_SCHEMA = k.CONSTRAINT_SCHEMA AND r.CONSTRAINT_NAME = k.CONSTRAINT_NAME
 AND r.TABLE_NAME = k.TABLE_NAME
WHERE ",
            $filter,
            r"
ORDER BY k.TABLE_SCHEMA, k.TABLE_NAME, k.CONSTRAINT_NAME, k.ORDINAL_POSITION
"
        )
    };
}

/// Foreign keys declared on the table.
pub(super) const FOREIGN_KEYS_SQL: &str =
    foreign_key_sql!("k.TABLE_SCHEMA = ? AND k.TABLE_NAME = ?");

/// Foreign keys declared on any table of a database, for the diagram.
pub(super) const fn foreign_keys_of_schema_sql() -> &'static str {
    foreign_key_sql!("k.TABLE_SCHEMA = ?")
}

/// Foreign keys of any table that reference this one.
pub(super) const REFERENCED_BY_SQL: &str =
    foreign_key_sql!("k.REFERENCED_TABLE_SCHEMA = ? AND k.REFERENCED_TABLE_NAME = ?");

pub(super) const TRIGGERS_SQL: &str = r"
SELECT TRIGGER_NAME, ACTION_TIMING, EVENT_MANIPULATION, ACTION_ORIENTATION, ACTION_STATEMENT
FROM information_schema.TRIGGERS
WHERE EVENT_OBJECT_SCHEMA = ? AND EVENT_OBJECT_TABLE = ?
ORDER BY TRIGGER_NAME
";

pub(super) const VIEW_SQL: &str = r"
SELECT VIEW_DEFINITION
FROM information_schema.VIEWS
WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?
";

/// `SHOW CREATE TABLE|VIEW` for `schema.table`. Identifiers cannot be parameters, so each is quoted with
/// backticks and any backtick inside doubled, which makes the name a single identifier whatever it holds.
pub(super) fn show_create_sql(view: bool, schema: &str, table: &str) -> String {
    let keyword = if view { "VIEW" } else { "TABLE" };
    format!(
        "SHOW CREATE {keyword} {}.{}",
        quote_identifier(schema),
        quote_identifier(table)
    )
}

pub(in crate::drivers::mysql) fn quote_identifier(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn show_create_quotes_both_names_and_doubles_backticks() {
        assert_eq!(
            show_create_sql(false, "app", "odd`name"),
            "SHOW CREATE TABLE `app`.`odd``name`"
        );
        assert_eq!(
            show_create_sql(true, "app", "v"),
            "SHOW CREATE VIEW `app`.`v`"
        );
    }

    #[test]
    fn the_foreign_key_queries_differ_only_in_their_filter() {
        assert!(FOREIGN_KEYS_SQL.contains("WHERE k.TABLE_SCHEMA = ? AND k.TABLE_NAME = ?"));
        assert!(REFERENCED_BY_SQL.contains("WHERE k.REFERENCED_TABLE_SCHEMA = ?"));
    }
}
