//! What the analysis must know about each engine on top of the splitter's lexical rules.

use crate::sql::dialect::{Dialect, MySql, Postgres, Sqlite};

/// Per-engine knowledge for checking names. Supporting a new engine means one more implementation.
pub(in crate::sql) trait Rules: Dialect {
    /// Whether a token opening with `quote` is a quoted name (an identifier) rather than a string.
    fn is_name_quote(&self, quote: u8) -> bool;

    /// Whether a double-quoted name falls back to being a string when no column has that name (SQLite), so it
    /// is never reported as a missing column.
    fn double_quoted_may_be_text(&self) -> bool {
        false
    }

    /// A schema the catalog leaves out on purpose (system catalogs): names in it are never checked.
    fn is_system_schema(&self, schema: &str) -> bool;

    /// An unqualified table name that may be a system relation the catalog leaves out.
    fn is_system_table(&self, table: &str) -> bool;

    /// Whether the catalog lists every schema a query may name, so an unknown schema is an error. False when
    /// some are left out (SQLite's attached and temporary databases).
    fn catalog_lists_every_schema(&self) -> bool {
        true
    }

    /// Columns every table has without listing them (`ctid`, `rowid`).
    fn hidden_columns(&self) -> &'static [&'static str];

    /// Whether the list after `DELETE FROM` names tables even when `USING` follows. In MySQL those are the
    /// aliases of the `USING` tables.
    fn delete_targets_are_tables_with_using(&self) -> bool {
        true
    }
}

impl Rules for Postgres {
    fn is_name_quote(&self, quote: u8) -> bool {
        quote == b'"'
    }

    fn is_system_schema(&self, schema: &str) -> bool {
        let schema = schema.to_ascii_lowercase();
        schema == "information_schema" || schema.starts_with("pg_")
    }

    fn is_system_table(&self, table: &str) -> bool {
        table.to_ascii_lowercase().starts_with("pg_")
    }

    fn hidden_columns(&self) -> &'static [&'static str] {
        &["ctid", "xmin", "xmax", "cmin", "cmax", "tableoid", "oid"]
    }
}

impl Rules for MySql {
    fn is_name_quote(&self, quote: u8) -> bool {
        quote == b'`'
    }

    fn is_system_schema(&self, schema: &str) -> bool {
        ["information_schema", "mysql", "performance_schema", "sys"]
            .iter()
            .any(|system| schema.eq_ignore_ascii_case(system))
    }

    fn is_system_table(&self, table: &str) -> bool {
        table.eq_ignore_ascii_case("dual")
    }

    fn hidden_columns(&self) -> &'static [&'static str] {
        &["_rowid"]
    }

    fn delete_targets_are_tables_with_using(&self) -> bool {
        false
    }
}

impl Rules for Sqlite {
    fn is_name_quote(&self, quote: u8) -> bool {
        matches!(quote, b'"' | b'`' | b'[')
    }

    fn double_quoted_may_be_text(&self) -> bool {
        true
    }

    fn is_system_schema(&self, schema: &str) -> bool {
        schema.eq_ignore_ascii_case("temp") || schema.eq_ignore_ascii_case("temporary")
    }

    fn is_system_table(&self, table: &str) -> bool {
        table.to_ascii_lowercase().starts_with("sqlite_")
    }

    fn catalog_lists_every_schema(&self) -> bool {
        false
    }

    fn hidden_columns(&self) -> &'static [&'static str] {
        &["rowid", "oid", "_rowid_"]
    }
}
