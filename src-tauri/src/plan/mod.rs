//! A statement's plan, read from each engine's own `EXPLAIN` into one tree: what every step does, on which
//! table and index, the rows and cost the planner expects and, when the statement ran, what it really
//! took. On top of the tree: which steps are expensive, and the indexes that are safe to suggest.
//!
//! The statements themselves are built in `sql::explain`; one parser per output format lives here.

mod alias;
pub mod commands;
mod condition;
mod highlight;
mod model;
mod mysql_json;
mod mysql_tree;
mod parsed;
mod postgres;
#[cfg(test)]
mod samples;
mod service;
mod sqlite;
mod suggest;

pub use model::{AnalyzeSupport, IndexSuggestion, PlanFlag, PlanNode, QueryPlan, SuggestionReason};
#[cfg(test)]
pub use samples::fixture_samples;
pub use service::{ExplainError, explain};
