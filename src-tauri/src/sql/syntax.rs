//! The SQL text work of one engine behind one object-safe trait, so an engine's syntax is picked once
//! (in [`crate::dialects`]) instead of matching on the engine at every call. The lexer stays generic over
//! `Dialect`: only the entry call is dynamic, the per-byte work is not.

use std::collections::HashMap;

use crate::domain::Cell;

use super::analysis::{self, Rules};
use super::dialect::{MySql, Postgres, Sqlite};
use super::tokens::Token;
use super::{
    BoundStatement, Catalog, ConditionIssue, MissingParameter, ReadOnlyRefusal, Rejection,
    ScriptCheck, StatementKind, StatementSpan, classify, condition, parameters, read_only,
    splitter, tokens,
};

/// What Oxbow does with SQL text, with one engine's lexical rules. See the free functions of
/// [`crate::sql`] for what each one means; they call these.
pub trait SqlSyntax: Sync {
    fn split(&self, script: &str) -> Vec<StatementSpan>;
    /// The statements of `piece` that end in a terminator, and the offset where the rest starts.
    /// `delimiter` is the current terminator, which a MySQL `DELIMITER` line changes.
    fn scan(&self, piece: &str, delimiter: &mut Vec<u8>) -> (Vec<StatementSpan>, usize);
    fn classify(&self, sql: &str) -> Result<StatementKind, Rejection>;
    fn classify_row_change(&self, sql: &str) -> Result<(), Rejection>;
    fn check_read_only(&self, sql: &str) -> Result<(), ReadOnlyRefusal>;
    fn parameter_names(&self, sql: &str) -> Vec<String>;
    fn bind_parameters(
        &self,
        sql: &str,
        values: &HashMap<String, Cell>,
        placeholder: &dyn Fn(usize) -> String,
    ) -> Result<BoundStatement, MissingParameter>;
    fn named_words<'a>(&self, sql: &'a str) -> Vec<&'a str>;
    /// The first token of `statement` when it is a bare word.
    fn leading_word<'a>(&self, statement: &'a str) -> Option<&'a str>;
    fn check_condition(&self, text: &str) -> Result<(), ConditionIssue>;
    fn has_comment(&self, text: &str) -> bool;
    fn check_script(&self, script: &str, catalog: Option<&Catalog>) -> ScriptCheck;
}

impl<D: Rules + Sync> SqlSyntax for D {
    fn split(&self, script: &str) -> Vec<StatementSpan> {
        splitter::split(self, script)
    }

    fn scan(&self, piece: &str, delimiter: &mut Vec<u8>) -> (Vec<StatementSpan>, usize) {
        let scan = splitter::scan(self, piece, delimiter);
        (scan.spans, scan.rest)
    }

    fn classify(&self, sql: &str) -> Result<StatementKind, Rejection> {
        let count = splitter::split(self, sql).len();
        classify::classify(self, count, sql)
    }

    fn classify_row_change(&self, sql: &str) -> Result<(), Rejection> {
        let count = splitter::split(self, sql).len();
        classify::classify_row_change(self, count, sql)
    }

    fn check_read_only(&self, sql: &str) -> Result<(), ReadOnlyRefusal> {
        read_only::check(self, sql)
    }

    fn parameter_names(&self, sql: &str) -> Vec<String> {
        parameters::names(self, sql)
    }

    fn bind_parameters(
        &self,
        sql: &str,
        values: &HashMap<String, Cell>,
        placeholder: &dyn Fn(usize) -> String,
    ) -> Result<BoundStatement, MissingParameter> {
        parameters::bind(self, sql, values, placeholder)
    }

    fn named_words<'a>(&self, sql: &'a str) -> Vec<&'a str> {
        tokens::tokens(self, sql)
            .into_iter()
            .filter_map(|token| match token {
                Token::Word(name) | Token::Quoted(name) => Some(name),
                Token::ExecutableComment => None,
            })
            .collect()
    }

    fn leading_word<'a>(&self, statement: &'a str) -> Option<&'a str> {
        match tokens::tokens(self, statement).first() {
            Some(Token::Word(word)) => Some(word),
            _ => None,
        }
    }

    fn check_condition(&self, text: &str) -> Result<(), ConditionIssue> {
        condition::check(self, text)
    }

    fn has_comment(&self, text: &str) -> bool {
        condition::has_comment(self, text)
    }

    fn check_script(&self, script: &str, catalog: Option<&Catalog>) -> ScriptCheck {
        analysis::check(self, script, catalog)
    }
}

pub const POSTGRES_SYNTAX: &dyn SqlSyntax = &Postgres;
/// MySQL and MariaDB share their lexical rules.
pub const MYSQL_SYNTAX: &dyn SqlSyntax = &MySql;
pub const SQLITE_SYNTAX: &dyn SqlSyntax = &Sqlite;
