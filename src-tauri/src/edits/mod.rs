//! Turns pending grid edits (updates, inserts, deletes) into parameterized SQL statements.
//! Pure functions: no I/O and no driver types.

mod builder;
mod dialect;
mod error;
mod inline;
mod key_filter;
mod service;
mod types;

pub use builder::build_statements;
pub use dialect::{Dialect, MYSQL_STATEMENTS, POSTGRES_STATEMENTS, SQLITE_STATEMENTS};
pub use error::EditError;
pub use inline::{LiteralWriter, inline_statement};
pub use key_filter::{KeyValue, filter_literal, key_filter};
pub use service::{ApplyEditsError, EditPreview, apply_edits, preview_edits};
pub use types::{PendingChange, Statement, TableRef};
