use crate::dialects::engine_dialect;
use crate::domain::{EngineKind, ReferentialAction};
use crate::edits::{MYSQL_STATEMENTS, POSTGRES_STATEMENTS, SQLITE_STATEMENTS};

use super::piece::{Ddl, Touched};
use super::types::{ColumnDef, SchemaChange};

/// The DDL syntax that differs between engines. Supporting a new engine means a new implementation and its
/// place in [`crate::dialects`].
pub(crate) trait DdlDialect: Sync {
    /// Quotes an identifier, doubling any embedded quote character.
    fn quote(&self, name: &str) -> String;
    /// A string literal holding `text` exactly (a comment).
    fn string_literal(&self, text: &str) -> String;
    /// The longest identifier the engine keeps, in bytes; default names are cut to fit.
    fn max_identifier(&self) -> usize;
    /// Whether a column of `data_type` takes a collation (text types). A collation on any other type is an
    /// error, so a column whose type stops being text loses it.
    fn collatable(&self, data_type: &str) -> bool;
    /// A column as it is written in `CREATE TABLE` and `ADD COLUMN`.
    fn column_definition(&self, column: &ColumnDef) -> String;
    /// What `CREATE TABLE` or `ADD COLUMN` leave out of `column` and needs its own statement (PostgreSQL keeps
    /// comments apart: `COMMENT ON COLUMN`).
    fn after_column_added(&self, table_sql: &str, column: &ColumnDef) -> Vec<String>;
    /// Renames `table_sql` (schema-qualified) to `new_name` in `schema`.
    fn rename_table(&self, table_sql: &str, schema: &str, new_name: &str) -> String;
    /// What turns `before` into `after` (same name); nothing when nothing changes.
    fn alter_column(&self, table_sql: &str, before: &ColumnDef, after: &ColumnDef) -> Vec<Ddl>;
    /// Sets the table's comment; `None` removes it.
    fn table_comment(&self, table_sql: &str, comment: Option<&str>) -> Ddl;
    fn drop_foreign_key(&self, table_sql: &str, name: &str) -> Ddl;
    /// An index called `name` (unquoted) on `columns_sql` (quoted, comma-separated).
    fn create_index(&self, table_sql: &str, name: &str, unique: bool, columns_sql: &str) -> Ddl;
    fn drop_index(&self, schema: &str, table_sql: &str, name: &str) -> Ddl;
    /// Whether DDL runs inside a transaction and is undone by `ROLLBACK`. When it is not (MySQL commits
    /// each statement on its own), a batch that fails halfway leaves the statements before it applied, so
    /// a table's consecutive changes are joined into one `ALTER TABLE` where they can be.
    fn transactional_ddl(&self) -> bool;
    /// Whether the engine can only make `change` by recreating the table.
    fn rebuilds_table(&self, _change: &SchemaChange) -> bool {
        false
    }
}

struct PostgresDdl;
struct MySqlDdl;
struct SqliteDdl;

/// `NO ACTION` and the rest, as both engines spell them.
pub(super) fn referential_action(action: ReferentialAction) -> &'static str {
    match action {
        ReferentialAction::NoAction => "NO ACTION",
        ReferentialAction::Restrict => "RESTRICT",
        ReferentialAction::Cascade => "CASCADE",
        ReferentialAction::SetNull => "SET NULL",
        ReferentialAction::SetDefault => "SET DEFAULT",
    }
}

/// `"name" type [COLLATE c] [NOT NULL] [DEFAULT expr]`, the part both engines share.
fn base_definition(dialect: &dyn DdlDialect, column: &ColumnDef) -> String {
    let mut sql = format!(
        "{} {}",
        dialect.quote(&column.name),
        column.data_type.trim()
    );
    sql.push_str(&collate_clause(dialect, column));
    if !column.nullable {
        sql.push_str(" NOT NULL");
    }
    if let Some(default) = &column.default {
        sql.push_str(" DEFAULT ");
        sql.push_str(default.trim());
    }
    sql
}

/// ` COLLATE "c"` when the column has a collation and its type takes one; nothing otherwise.
fn collate_clause(dialect: &dyn DdlDialect, column: &ColumnDef) -> String {
    column
        .collation
        .as_deref()
        .map(str::trim)
        .filter(|collation| !collation.is_empty() && dialect.collatable(&column.data_type))
        .map(|collation| format!(" COLLATE {}", dialect.quote(collation)))
        .unwrap_or_default()
}

/// The type's name without its length, precision or array brackets, lower-cased: `varchar(40)` is
/// `varchar`, `character varying(40)[]` is `character varying`.
fn base_type(data_type: &str) -> String {
    let lower = data_type.trim().to_ascii_lowercase();
    let without_array = lower.trim_end_matches("[]");
    without_array
        .split('(')
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// A comment as the column or table keeps it: an empty one is none.
fn comment_text(comment: Option<&str>) -> Option<&str> {
    comment.filter(|comment| !comment.is_empty())
}

impl PostgresDdl {
    fn comment_on_column(&self, table_sql: &str, column: &str, comment: Option<&str>) -> String {
        format!(
            "COMMENT ON COLUMN {table_sql}.{} IS {}",
            self.quote(column),
            comment_text(comment)
                .map_or_else(|| "NULL".to_owned(), |text| self.string_literal(text))
        )
    }
}

impl DdlDialect for PostgresDdl {
    fn quote(&self, name: &str) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }

    fn string_literal(&self, text: &str) -> String {
        POSTGRES_STATEMENTS.string_literal(text)
    }

    fn max_identifier(&self) -> usize {
        63
    }

    fn collatable(&self, data_type: &str) -> bool {
        matches!(
            base_type(data_type).as_str(),
            "text"
                | "varchar"
                | "character varying"
                | "char"
                | "character"
                | "bpchar"
                | "citext"
                | "name"
        )
    }

    /// An auto-increment column is an identity: `GENERATED BY DEFAULT AS IDENTITY`, which also lets a row
    /// set its own value, as MySQL's `AUTO_INCREMENT` does.
    fn column_definition(&self, column: &ColumnDef) -> String {
        let mut sql = base_definition(self, column);
        if column.auto_increment {
            sql.push_str(" GENERATED BY DEFAULT AS IDENTITY");
        }
        sql
    }

    fn after_column_added(&self, table_sql: &str, column: &ColumnDef) -> Vec<String> {
        comment_text(column.comment.as_deref())
            .map(|comment| self.comment_on_column(table_sql, &column.name, Some(comment)))
            .into_iter()
            .collect()
    }

    fn rename_table(&self, table_sql: &str, _schema: &str, new_name: &str) -> String {
        format!("ALTER TABLE {table_sql} RENAME TO {}", self.quote(new_name))
    }

    /// One `ALTER TABLE` with a clause per difference, and `COMMENT ON COLUMN` when the comment changes. A new
    /// type converts the values with a cast (`USING "c"::type`), so changes such as `text` to `integer` work
    /// when the values allow it; it keeps the column's collation while the type takes one.
    fn alter_column(&self, table_sql: &str, before: &ColumnDef, after: &ColumnDef) -> Vec<Ddl> {
        let column = self.quote(&after.name);
        let mut clauses = Vec::new();
        let new_type = before.data_type.trim() != after.data_type.trim();
        if new_type || collate_clause(self, before) != collate_clause(self, after) {
            let data_type = after.data_type.trim();
            let collate = collate_clause(self, after);
            let cast = if new_type {
                format!(" USING {column}::{data_type}")
            } else {
                String::new()
            };
            clauses.push(format!(
                "ALTER COLUMN {column} TYPE {data_type}{collate}{cast}"
            ));
        }
        if before.nullable != after.nullable {
            let change = if after.nullable { "DROP" } else { "SET" };
            clauses.push(format!("ALTER COLUMN {column} {change} NOT NULL"));
        }
        if before.default != after.default {
            clauses.push(match &after.default {
                Some(default) => format!("ALTER COLUMN {column} SET DEFAULT {}", default.trim()),
                None => format!("ALTER COLUMN {column} DROP DEFAULT"),
            });
        }
        if before.auto_increment != after.auto_increment {
            clauses.push(if after.auto_increment {
                format!("ALTER COLUMN {column} ADD GENERATED BY DEFAULT AS IDENTITY")
            } else {
                format!("ALTER COLUMN {column} DROP IDENTITY IF EXISTS")
            });
        }
        let mut statements = Vec::new();
        if !clauses.is_empty() {
            statements.push(format!("ALTER TABLE {table_sql} {}", clauses.join(", ")));
        }
        if comment_text(before.comment.as_deref()) != comment_text(after.comment.as_deref()) {
            statements.push(self.comment_on_column(
                table_sql,
                &after.name,
                after.comment.as_deref(),
            ));
        }
        statements.into_iter().map(Ddl::Statement).collect()
    }

    fn table_comment(&self, table_sql: &str, comment: Option<&str>) -> Ddl {
        Ddl::Statement(format!(
            "COMMENT ON TABLE {table_sql} IS {}",
            comment_text(comment)
                .map_or_else(|| "NULL".to_owned(), |text| self.string_literal(text))
        ))
    }

    fn drop_foreign_key(&self, table_sql: &str, name: &str) -> Ddl {
        Ddl::clause(
            table_sql,
            format!("DROP CONSTRAINT {}", self.quote(name)),
            vec![Touched::key(name)],
        )
    }

    fn create_index(&self, table_sql: &str, name: &str, unique: bool, columns_sql: &str) -> Ddl {
        Ddl::Statement(format!(
            "CREATE {}INDEX {} ON {table_sql} ({columns_sql})",
            if unique { "UNIQUE " } else { "" },
            self.quote(name)
        ))
    }

    /// An index lives in its table's schema.
    fn drop_index(&self, schema: &str, _table_sql: &str, name: &str) -> Ddl {
        Ddl::Statement(format!(
            "DROP INDEX {}.{}",
            self.quote(schema),
            self.quote(name)
        ))
    }

    fn transactional_ddl(&self) -> bool {
        true
    }
}

impl DdlDialect for MySqlDdl {
    fn quote(&self, name: &str) -> String {
        format!("`{}`", name.replace('`', "``"))
    }

    fn string_literal(&self, text: &str) -> String {
        MYSQL_STATEMENTS.string_literal(text)
    }

    fn max_identifier(&self) -> usize {
        64
    }

    fn collatable(&self, data_type: &str) -> bool {
        matches!(
            base_type(data_type).as_str(),
            "char" | "varchar" | "tinytext" | "text" | "mediumtext" | "longtext" | "enum" | "set"
        )
    }

    /// Adds what MySQL keeps on the column itself: `AUTO_INCREMENT`, `ON UPDATE` and the comment.
    fn column_definition(&self, column: &ColumnDef) -> String {
        let mut sql = base_definition(self, column);
        if column.auto_increment {
            sql.push_str(" AUTO_INCREMENT");
        }
        if let Some(on_update) = &column.on_update {
            sql.push_str(" ON UPDATE ");
            sql.push_str(on_update.trim());
        }
        if let Some(comment) = comment_text(column.comment.as_deref()) {
            sql.push_str(" COMMENT ");
            sql.push_str(&self.string_literal(comment));
        }
        sql
    }

    /// The comment is part of the definition already.
    fn after_column_added(&self, _table_sql: &str, _column: &ColumnDef) -> Vec<String> {
        Vec::new()
    }

    fn rename_table(&self, table_sql: &str, schema: &str, new_name: &str) -> String {
        format!(
            "RENAME TABLE {table_sql} TO {}.{}",
            self.quote(schema),
            self.quote(new_name)
        )
    }

    /// `MODIFY COLUMN` restates the whole column, so `after` carries what is kept (see `ColumnDef`).
    fn alter_column(&self, table_sql: &str, before: &ColumnDef, after: &ColumnDef) -> Vec<Ddl> {
        if before == after {
            return Vec::new();
        }
        vec![Ddl::clause(
            table_sql,
            format!("MODIFY COLUMN {}", self.column_definition(after)),
            vec![Touched::column(&after.name)],
        )]
    }

    /// MySQL has no "no comment": an empty one removes it.
    fn table_comment(&self, table_sql: &str, comment: Option<&str>) -> Ddl {
        Ddl::clause(
            table_sql,
            format!(
                "COMMENT = {}",
                self.string_literal(comment_text(comment).unwrap_or_default())
            ),
            Vec::new(),
        )
    }

    fn drop_foreign_key(&self, table_sql: &str, name: &str) -> Ddl {
        Ddl::clause(
            table_sql,
            format!("DROP FOREIGN KEY {}", self.quote(name)),
            vec![Touched::key(name)],
        )
    }

    /// A clause of `ALTER TABLE` rather than `CREATE INDEX`, so it joins the table's other changes.
    fn create_index(&self, table_sql: &str, name: &str, unique: bool, columns_sql: &str) -> Ddl {
        Ddl::clause(
            table_sql,
            format!(
                "ADD {}INDEX {} ({columns_sql})",
                if unique { "UNIQUE " } else { "" },
                self.quote(name)
            ),
            vec![Touched::key(name)],
        )
    }

    fn drop_index(&self, _schema: &str, table_sql: &str, name: &str) -> Ddl {
        Ddl::clause(
            table_sql,
            format!("DROP INDEX {}", self.quote(name)),
            vec![Touched::key(name)],
        )
    }

    fn transactional_ddl(&self) -> bool {
        false
    }
}

/// What stands in for a change `rebuild` makes; it never runs.
const SQLITE_REBUILD: &str = "-- recreates the table";

impl DdlDialect for SqliteDdl {
    fn quote(&self, name: &str) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }

    fn string_literal(&self, text: &str) -> String {
        SQLITE_STATEMENTS.string_literal(text)
    }

    /// SQLite has no limit worth cutting a default name for.
    fn max_identifier(&self) -> usize {
        255
    }

    fn collatable(&self, data_type: &str) -> bool {
        let base = base_type(data_type);
        base.contains("char") || base.contains("clob") || base.contains("text")
    }

    fn column_definition(&self, column: &ColumnDef) -> String {
        base_definition(self, column)
    }

    fn after_column_added(&self, _table_sql: &str, _column: &ColumnDef) -> Vec<String> {
        Vec::new()
    }

    fn rename_table(&self, table_sql: &str, _schema: &str, new_name: &str) -> String {
        format!("ALTER TABLE {table_sql} RENAME TO {}", self.quote(new_name))
    }

    fn alter_column(&self, _table_sql: &str, before: &ColumnDef, after: &ColumnDef) -> Vec<Ddl> {
        // SQLite has no comments, so a change to one alone changes nothing.
        let unchanged = before.data_type.trim() == after.data_type.trim()
            && before.nullable == after.nullable
            && before.default == after.default
            && before.collation == after.collation;
        if unchanged {
            return Vec::new();
        }
        vec![Ddl::Statement(SQLITE_REBUILD.to_owned())]
    }

    /// The UI offers no comments here; one that arrives anyway fails rather than vanish.
    fn table_comment(&self, _table_sql: &str, _comment: Option<&str>) -> Ddl {
        Ddl::Statement("COMMENT ON TABLE is not available in SQLite".to_owned())
    }

    fn drop_foreign_key(&self, _table_sql: &str, _name: &str) -> Ddl {
        Ddl::Statement(SQLITE_REBUILD.to_owned())
    }

    /// The index takes the table's schema on its own name: `ON` only accepts the bare table.
    fn create_index(&self, table_sql: &str, name: &str, unique: bool, columns_sql: &str) -> Ddl {
        let (qualifier, table) = table_sql.rsplit_once("\".\"").map_or_else(
            || (String::new(), table_sql.to_owned()),
            |(schema, table)| (format!("{schema}\"."), format!("\"{table}")),
        );
        Ddl::Statement(format!(
            "CREATE {}INDEX {qualifier}{} ON {table} ({columns_sql})",
            if unique { "UNIQUE " } else { "" },
            self.quote(name)
        ))
    }

    fn drop_index(&self, schema: &str, _table_sql: &str, name: &str) -> Ddl {
        Ddl::Statement(format!(
            "DROP INDEX {}.{}",
            self.quote(schema),
            self.quote(name)
        ))
    }

    fn transactional_ddl(&self) -> bool {
        true
    }

    fn rebuilds_table(&self, change: &SchemaChange) -> bool {
        matches!(
            change,
            SchemaChange::AlterColumn { .. }
                | SchemaChange::AddForeignKey { .. }
                | SchemaChange::DropForeignKey { .. }
                | SchemaChange::DropColumn { .. }
        )
    }
}

/// Whether `engine` runs DDL inside a transaction (see [`DdlDialect::transactional_ddl`]).
pub fn transactional_ddl(engine: EngineKind) -> bool {
    engine_dialect(engine).ddl.transactional_ddl()
}

pub(crate) const POSTGRES_DDL: &dyn DdlDialect = &PostgresDdl;
pub(crate) const MYSQL_DDL: &dyn DdlDialect = &MySqlDdl;
pub(crate) const SQLITE_DDL: &dyn DdlDialect = &SqliteDdl;
