//! The one place that knows which SQL dialect each engine speaks.
//!
//! Each feature defines the trait for the part of the dialect it needs (its DDL, its administration SQL, how it
//! imports) and implements it per engine, next to the rest of the feature. This module puts the parts of each
//! engine together, so the code that uses them asks `engine_dialect(engine)` instead of matching on the engine.
//! Supporting a new engine means one implementation per trait and one more [`EngineDialect`] here: the struct
//! makes the compiler point at every part that is missing.

use crate::admin::{AdminDialect, MYSQL_ADMIN, POSTGRES_ADMIN};
use crate::data_search::{MYSQL_SEARCH, POSTGRES_SEARCH, SQLITE_SEARCH, SearchDialect};
use crate::ddl::{DdlDialect, MYSQL_DDL, POSTGRES_DDL, SQLITE_DDL};
use crate::definitions::{
    DefinitionDialect, MYSQL_DEFINITIONS, POSTGRES_DEFINITIONS, SQLITE_DEFINITIONS,
};
use crate::domain::EngineKind;
use crate::edits::{Dialect, MYSQL_STATEMENTS, POSTGRES_STATEMENTS, SQLITE_STATEMENTS};
use crate::import::{ImportDialect, MYSQL_IMPORT, POSTGRES_IMPORT, SQLITE_IMPORT};
use crate::sql::{
    MARIADB_PLANS, MYSQL_PLANS, MYSQL_SYNTAX, POSTGRES_PLANS, POSTGRES_SYNTAX, PlanDialect,
    SQLITE_PLANS, SQLITE_SYNTAX, SqlSyntax,
};

/// Everything Oxbow needs to know about how one engine writes and reads SQL.
pub struct EngineDialect {
    /// Splitting, classifying and checking SQL text.
    pub(crate) syntax: &'static dyn SqlSyntax,
    /// Quoting, literals and placeholders for the statements Oxbow writes.
    pub(crate) statements: &'static dyn Dialect,
    /// How a query's plan is asked for.
    pub(crate) plans: &'static dyn PlanDialect,
    /// Schema changes from the diagram.
    pub(crate) ddl: &'static dyn DdlDialect,
    /// Server administration; `None` for an engine without a server (SQLite opens a file).
    pub(crate) admin: Option<&'static dyn AdminDialect>,
    /// Column types and values for imported files.
    pub(crate) import: &'static dyn ImportDialect,
    /// Replacing the definition of a view, function, procedure or trigger.
    pub(crate) definitions: &'static dyn DefinitionDialect,
    /// Searching table data.
    pub(crate) search: &'static dyn SearchDialect,
}

static POSTGRES: EngineDialect = EngineDialect {
    syntax: POSTGRES_SYNTAX,
    statements: POSTGRES_STATEMENTS,
    plans: POSTGRES_PLANS,
    ddl: POSTGRES_DDL,
    admin: Some(POSTGRES_ADMIN),
    import: POSTGRES_IMPORT,
    definitions: POSTGRES_DEFINITIONS,
    search: POSTGRES_SEARCH,
};

static MYSQL: EngineDialect = EngineDialect {
    syntax: MYSQL_SYNTAX,
    statements: MYSQL_STATEMENTS,
    plans: MYSQL_PLANS,
    ddl: MYSQL_DDL,
    admin: Some(MYSQL_ADMIN),
    import: MYSQL_IMPORT,
    definitions: MYSQL_DEFINITIONS,
    search: MYSQL_SEARCH,
};

/// MariaDB speaks MySQL's SQL, except for how it asks for a plan with run times.
static MARIADB: EngineDialect = EngineDialect {
    plans: MARIADB_PLANS,
    ..MYSQL
};

static SQLITE: EngineDialect = EngineDialect {
    syntax: SQLITE_SYNTAX,
    statements: SQLITE_STATEMENTS,
    plans: SQLITE_PLANS,
    ddl: SQLITE_DDL,
    admin: None,
    import: SQLITE_IMPORT,
    definitions: SQLITE_DEFINITIONS,
    search: SQLITE_SEARCH,
};

/// The dialect of `engine`.
pub fn engine_dialect(engine: EngineKind) -> &'static EngineDialect {
    match engine {
        EngineKind::Postgres => &POSTGRES,
        EngineKind::MySql => &MYSQL,
        EngineKind::MariaDb => &MARIADB,
        EngineKind::Sqlite => &SQLITE,
    }
}
