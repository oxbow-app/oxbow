//! Splits an SQL script into individual statements so each one can be run on its own.
//! Pure functions: no I/O and no driver types.
//!
//! The splitter is a single pass over the bytes of the script. It never splits on a `;` that sits inside a string,
//! a quoted identifier, a comment, or (per engine) a dollar-quoted body, a `BEGIN ATOMIC` body or a custom
//! `DELIMITER` section. Every special character is ASCII, and UTF-8 continuation bytes are never ASCII, so scanning
//! bytes never produces an offset in the middle of a character.
//!
//! Per-engine lexical rules live in `dialect`; supporting a new engine means a new `Dialect` implementation,
//! which [`SqlSyntax`] wraps, and its place in [`crate::dialects`].

mod analysis;
mod classify;
pub mod commands;
mod condition;
mod dialect;
mod explain;
mod parameters;
mod read_only;
pub mod service;
mod splitter;
mod stream;
mod syntax;
mod tokens;
mod utf16;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use crate::dialects::engine_dialect;
use crate::domain::{Cell, EngineKind};

pub use analysis::{
    Catalog, CatalogTable, ScriptCheck, SqlDiagnostic, SqlProblem, TableColumns, check_script,
};
pub use classify::{Rejection, StatementKind};
pub use condition::ConditionIssue;
pub use explain::{
    ExplainRefusal, MARIADB_PLANS, MYSQL_PLANS, POSTGRES_PLANS, PlanDialect, PlanFormat,
    PlanStatement, SQLITE_PLANS, analyze_refusal, explain_statement, plan_statement,
};
pub use parameters::{BoundStatement, MissingParameter};
pub use read_only::ReadOnlyRefusal;
pub use service::Utf16Span;
pub use stream::ScriptStream;
pub use syntax::{MYSQL_SYNTAX, POSTGRES_SYNTAX, SQLITE_SYNTAX, SqlSyntax};
pub use utf16::{Utf16Converter, utf16_to_byte};

/// The lexical rules of `engine`.
fn syntax(engine: EngineKind) -> &'static dyn SqlSyntax {
    engine_dialect(engine).syntax
}

/// One statement of a script, as byte offsets into the script.
///
/// The span is trimmed of surrounding whitespace and excludes the terminating delimiter. Both offsets are
/// always `char` boundaries of the script it was produced from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatementSpan {
    pub start: usize,
    pub end: usize,
}

impl StatementSpan {
    /// The statement text. `script` must be the script this span was produced from.
    pub fn text<'a>(&self, script: &'a str) -> &'a str {
        script.get(self.start..self.end).unwrap_or_default()
    }
}

/// Splits `script` into its statements, in order.
///
/// Chunks made only of whitespace and comments are dropped (and so are client-side commands such as MySQL's
/// `DELIMITER`). A trailing statement without a terminator is included. Unterminated strings or comments swallow
/// the rest of the script into the statement they started in.
pub fn split_statements(engine: EngineKind, script: &str) -> Vec<StatementSpan> {
    syntax(engine).split(script)
}

/// What `sql` does, if it is exactly one statement this can classify. See [`classify::classify`] for the
/// rules and their limits.
pub fn classify_statement(engine: EngineKind, sql: &str) -> Result<StatementKind, Rejection> {
    syntax(engine).classify(sql)
}

/// Checks that every statement of `sql` may run on a read-only connection. See [`read_only`] for what is
/// refused and why.
pub fn check_read_only(engine: EngineKind, sql: &str) -> Result<(), ReadOnlyRefusal> {
    syntax(engine).check_read_only(sql)
}

/// The names of the query parameters of `sql` (`:name`, and `?` where the engine uses it), each once, in the
/// order they first appear. See [`parameters`] for what is not a parameter.
pub fn parameter_names(engine: EngineKind, sql: &str) -> Vec<String> {
    syntax(engine).parameter_names(sql)
}

/// `sql` with its query parameters replaced by the engine's placeholders, and their values from `values`
/// in placeholder order, for the driver to bind. Fails on the first parameter without a value.
pub fn bind_parameters(
    engine: EngineKind,
    sql: &str,
    values: &HashMap<String, Cell>,
) -> Result<BoundStatement, MissingParameter> {
    let statements = engine_dialect(engine).statements;
    syntax(engine).bind_parameters(sql, values, &|index| statements.placeholder(index))
}

/// Checks that `sql` is exactly one plain row change (`INSERT`, `UPDATE` or `DELETE`). See
/// [`classify::classify_row_change`] for what else is rejected.
pub fn classify_row_change(engine: EngineKind, sql: &str) -> Result<(), Rejection> {
    syntax(engine).classify_row_change(sql)
}

/// The names `sql` mentions, in order: bare words (keywords among them) and the text of quoted identifiers,
/// outside strings and comments, with the splitter's lexical rules. For checks that a statement does not
/// name something. MySQL executable comments give nothing here; [`classify_statement`] rejects them.
pub fn named_words(engine: EngineKind, sql: &str) -> Vec<&str> {
    syntax(engine).named_words(sql)
}

/// Checks that `text` can sit inside one statement as a condition (a table tab's `WHERE` filter) without
/// ending it or swallowing what follows. Uses the splitter's lexical rules for the engine.
pub fn check_condition(engine: EngineKind, text: &str) -> Result<(), ConditionIssue> {
    syntax(engine).check_condition(text)
}

/// Checks that `text` can sit inside a DDL statement as a type or a default expression: everything
/// `check_condition` asks, and no comment either, since one would hide the rest of the line (`NOT NULL`).
pub fn check_fragment(engine: EngineKind, text: &str) -> Result<(), ConditionIssue> {
    check_condition(engine, text)?;
    if syntax(engine).has_comment(text) {
        return Err(ConditionIssue::Comment);
    }
    Ok(())
}

/// The statement "under the cursor", for "run the current statement".
///
/// `cursor` is a byte offset into `script`. The rule: the statement is the last one that starts at or before the
/// cursor, so a cursor inside a statement, on its `;`, right after it, or in the whitespace before the next one
/// belongs to that statement. A cursor in the whitespace before the first statement selects the first one, and a
/// cursor past the end selects the last one. Comments directly above a statement are part of that statement.
/// Returns `None` when the script has no statements.
pub fn statement_at(engine: EngineKind, script: &str, cursor: usize) -> Option<StatementSpan> {
    let spans = split_statements(engine, script);
    let after = spans.partition_point(|span| span.start <= cursor);
    spans.get(after.saturating_sub(1)).copied()
}
