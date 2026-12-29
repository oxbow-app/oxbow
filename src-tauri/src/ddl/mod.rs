//! Schema changes made in the diagram (tables, columns, foreign keys, indexes) turned into DDL. Pure: no
//! driver types and no I/O, like `edits/` for grid edits.
//!
//! Identifiers are always quoted by the engine's rules. Types and defaults are SQL the user typed on
//! purpose; each one is checked to be a single fragment (`sql::check_fragment`) so it cannot end the
//! statement or comment out the rest of it.

mod builder;
mod create_table;
mod dialect;
mod error;
mod piece;
mod rebuild;
mod service;
mod types;

pub use builder::{DdlStatement, build_schema_changes};
pub use create_table::CreateTable;
pub use dialect::transactional_ddl;
pub(crate) use dialect::{DdlDialect, MYSQL_DDL, POSTGRES_DDL, SQLITE_DDL};
pub use error::{DdlError, InvalidSchemaChange};
pub use service::{ApplySchemaChangesError, apply_schema_changes, preview_schema_changes};
pub use types::{ColumnDef, SchemaChange};
