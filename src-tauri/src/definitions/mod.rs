//! Editing the definition of a function, procedure or trigger: a tab tied to the object holds its `CREATE`
//! script, and Apply replaces the object with what the user wrote. How each engine replaces an object lives
//! in one dialect per engine; reading the current definition is the drivers' `SchemaObjectReader`.

pub mod commands;
mod dialect;
mod error;
mod plan;
mod service;
mod target;

pub(crate) use dialect::{
    DefinitionDialect, MYSQL_DEFINITIONS, POSTGRES_DEFINITIONS, SQLITE_DEFINITIONS,
};
pub use error::{DefinitionError, DefinitionOutcome, DefinitionRefusal};
pub use service::{DefinitionService, replace_definition};
