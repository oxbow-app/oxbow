//! How each engine replaces the definition of a routine or trigger. The rest of `definitions` asks this
//! trait and never matches on the engine.

use crate::domain::{SchemaObjectKind, SchemaObjectRef};
use crate::edits::{MYSQL_STATEMENTS, POSTGRES_STATEMENTS, SQLITE_STATEMENTS};

pub(crate) trait DefinitionDialect: Sync {
    /// Whether Oxbow edits objects of `kind` on this engine.
    fn edits(&self, kind: SchemaObjectKind) -> bool;

    /// The statement that removes `object` before its new definition runs, or `None` when the new
    /// `CREATE` replaces it by itself (PostgreSQL's `CREATE OR REPLACE FUNCTION`).
    fn drop_statement(&self, schema: &str, object: &SchemaObjectRef) -> Option<String>;

    /// Whether the drop and the new definition run in one transaction, so a failure changes nothing. When
    /// not (MySQL commits each DDL statement), a failed definition is followed by the old one.
    fn transactional(&self) -> bool;

    /// The database the side connection opens in, so unqualified names in the definition land in `schema`
    /// (MySQL, where a schema is a database); `None` keeps the session's.
    fn database_for(&self, schema: &str) -> Option<String>;
}

/// PostgreSQL: routines with `CREATE OR REPLACE`, triggers dropped and created again; DDL is transactional.
struct Postgres;

impl DefinitionDialect for Postgres {
    fn edits(&self, kind: SchemaObjectKind) -> bool {
        is_routine_or_trigger(kind)
    }

    fn drop_statement(&self, schema: &str, object: &SchemaObjectRef) -> Option<String> {
        if object.kind != SchemaObjectKind::Trigger {
            return None;
        }
        let quote = |name: &str| POSTGRES_STATEMENTS.quote_identifier(name);
        Some(format!(
            "DROP TRIGGER {} ON {}.{}",
            quote(&object.name),
            quote(schema),
            quote(object.table.as_deref().unwrap_or_default())
        ))
    }

    fn transactional(&self) -> bool {
        true
    }

    fn database_for(&self, _schema: &str) -> Option<String> {
        None
    }
}

/// MySQL and MariaDB: no `CREATE OR REPLACE` for every kind, so the object is dropped and created again;
/// each DDL statement commits by itself.
struct MySql;

impl DefinitionDialect for MySql {
    fn edits(&self, kind: SchemaObjectKind) -> bool {
        is_routine_or_trigger(kind)
    }

    fn drop_statement(&self, schema: &str, object: &SchemaObjectRef) -> Option<String> {
        let keyword = match object.kind {
            SchemaObjectKind::Function => "FUNCTION",
            SchemaObjectKind::Procedure => "PROCEDURE",
            SchemaObjectKind::Trigger => "TRIGGER",
            SchemaObjectKind::Sequence | SchemaObjectKind::Enum | SchemaObjectKind::Event => {
                return None;
            }
        };
        let quote = |name: &str| MYSQL_STATEMENTS.quote_identifier(name);
        Some(format!(
            "DROP {keyword} IF EXISTS {}.{}",
            quote(schema),
            quote(&object.name)
        ))
    }

    fn transactional(&self) -> bool {
        false
    }

    fn database_for(&self, schema: &str) -> Option<String> {
        Some(schema.to_owned())
    }
}

/// SQLite: only triggers (it has no routines), dropped and created again in one transaction.
struct Sqlite;

impl DefinitionDialect for Sqlite {
    fn edits(&self, kind: SchemaObjectKind) -> bool {
        kind == SchemaObjectKind::Trigger
    }

    fn drop_statement(&self, schema: &str, object: &SchemaObjectRef) -> Option<String> {
        let quote = |name: &str| SQLITE_STATEMENTS.quote_identifier(name);
        Some(format!(
            "DROP TRIGGER {}.{}",
            quote(schema),
            quote(&object.name)
        ))
    }

    fn transactional(&self) -> bool {
        true
    }

    fn database_for(&self, _schema: &str) -> Option<String> {
        None
    }
}

fn is_routine_or_trigger(kind: SchemaObjectKind) -> bool {
    matches!(
        kind,
        SchemaObjectKind::Function | SchemaObjectKind::Procedure | SchemaObjectKind::Trigger
    )
}

pub(crate) const POSTGRES_DEFINITIONS: &dyn DefinitionDialect = &Postgres;
pub(crate) const MYSQL_DEFINITIONS: &dyn DefinitionDialect = &MySql;
pub(crate) const SQLITE_DEFINITIONS: &dyn DefinitionDialect = &Sqlite;
