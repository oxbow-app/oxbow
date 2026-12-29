//! Server administration: the server's sessions (Processes), creating and dropping databases, and users with
//! their privileges. Engine SQL lives in one dialect per server engine; SQLite, which opens a file, has none.

mod builder;
pub mod commands;
mod dialect;
mod error;
mod mysql;
mod postgres;
mod reads;
mod rows;
mod script;
mod service;
mod types;
mod validation;

pub use builder::{Password, ReadableSchemas, user_change_script};
pub(crate) use dialect::{AdminDialect, MYSQL_ADMIN, POSTGRES_ADMIN};
pub use error::{AdminError, AdminRefusal};
pub use script::{AdminScript, run_script};
pub use service::{AdminService, StopProcess};
pub use types::{
    AdminOptions, DatabaseChange, GrantScope, ProcessList, ScopeKind, ScopePrivileges,
    ServerProcess, ServerUser, UserChange, UserGrant, UserRef,
};
pub use validation::{MAX_USER_NAME_LEN, PASSWORD_PLACEHOLDER, is_plain_name};
