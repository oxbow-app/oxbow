//! Search Data: finds a value in every table of a scope, table by table, on a connection of its own, and
//! reports how many rows of each table hold it, with the filter that shows them in the table's tab.
//!
//! What the condition looks like on each engine (which columns are text, case-insensitive matching, casts)
//! lives in one dialect per engine; the rest is engine neutral.

pub mod commands;
mod condition;
mod dialect;
#[cfg(test)]
mod fixtures;
mod mysql;
mod postgres;
mod service;
mod sqlite;
mod types;

pub use condition::match_condition;
pub(crate) use dialect::{MYSQL_SEARCH, POSTGRES_SEARCH, SQLITE_SEARCH, SearchDialect};
pub use service::search_tables;
pub use types::{
    MatchMode, SearchEvent, SearchOptions, SearchRequest, SearchSummary, SearchTable, SkipReason,
};
