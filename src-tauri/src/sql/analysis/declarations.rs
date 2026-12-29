//! What a script's other statements may create or change, so the names they bring are never reported.

use std::collections::HashSet;

use super::lexer::{Lexed, Token};

/// Statements that read or manage objects without creating or reshaping any: their names declare nothing.
const NOT_DECLARING: &[&str] = &[
    "analyse",
    "analyze",
    "begin",
    "check",
    "checkpoint",
    "checksum",
    "close",
    "cluster",
    "comment",
    "commit",
    "deallocate",
    "desc",
    "describe",
    "discard",
    "end",
    "explain",
    "fetch",
    "flush",
    "grant",
    "handler",
    "help",
    "kill",
    "listen",
    "lock",
    "move",
    "notify",
    "optimize",
    "pragma",
    "refresh",
    "reindex",
    "release",
    "repair",
    "reset",
    "revoke",
    "rollback",
    "savepoint",
    "show",
    "start",
    "truncate",
    "unlisten",
    "unlock",
    "vacuum",
];

/// Words between `CREATE` and the kind of object.
const CREATE_MODIFIERS: &[&str] = &[
    "or",
    "replace",
    "temp",
    "temporary",
    "unlogged",
    "global",
    "local",
    "materialized",
    "recursive",
    "if",
    "not",
    "exists",
];

/// First words of queries and row changes.
const QUERY_WORDS: &[&str] = &[
    "select", "with", "insert", "replace", "update", "delete", "values", "table",
];

#[derive(Debug, Default)]
pub(super) struct Declarations {
    /// Lowercase names that statements the analysis does not follow mention: they may exist without the
    /// catalog knowing, as tables, columns, schemas or aliases.
    pub(super) names: HashSet<String>,
    /// Lowercase names of tables and views the script creates: their columns may differ from the catalog's.
    pub(super) created: HashSet<String>,
}

impl Declarations {
    /// Takes in a statement the parser does not follow.
    pub(super) fn add(&mut self, lexed: &Lexed) {
        let tokens = &lexed.tokens;
        let Some(first) = tokens.first() else {
            return;
        };
        if NOT_DECLARING.iter().any(|word| first.is_word(word)) {
            return;
        }
        self.names
            .extend(tokens.iter().filter(|token| token.is_name()).map(lowercase));
        if let Some(created) = created_relation(tokens) {
            self.created.insert(created);
            return;
        }
        if QUERY_WORDS.iter().any(|word| first.is_word(word))
            && let Some(target) = into_target(tokens)
        {
            // `SELECT ... INTO [TEMP] [TABLE] new_table` (PostgreSQL) creates a table.
            self.created.insert(target);
        }
    }
}

/// The name after a query's `INTO` (and `TEMP`, `TABLE`...), if it has one.
fn into_target(tokens: &[Token]) -> Option<String> {
    let into = tokens.iter().position(|token| token.is_word("into"))?;
    tokens
        .iter()
        .skip(into + 1)
        .find(|token| {
            token.is_name()
                && !["temp", "temporary", "unlogged", "table"]
                    .iter()
                    .any(|word| token.is_word(word))
        })
        .map(lowercase)
}

fn lowercase(token: &Token) -> String {
    token.value.to_lowercase()
}

/// The table or view a `CREATE [OR REPLACE] [TEMP] TABLE|VIEW [IF NOT EXISTS] name` makes.
fn created_relation(tokens: &[Token]) -> Option<String> {
    let mut index = 1;
    if !tokens.first()?.is_word("create") {
        return None;
    }
    while tokens
        .get(index)
        .is_some_and(|token| CREATE_MODIFIERS.iter().any(|word| token.is_word(word)))
    {
        index += 1;
    }
    let kind = tokens.get(index)?;
    if !kind.is_word("table") && !kind.is_word("view") {
        return None;
    }
    index += 1;
    while tokens.get(index).is_some_and(|token| {
        ["if", "not", "exists"]
            .iter()
            .any(|word| token.is_word(word))
    }) {
        index += 1;
    }
    let mut name = tokens.get(index).filter(|token| token.is_name())?;
    while tokens
        .get(index + 1)
        .is_some_and(|token| token.is_punct(b'.'))
    {
        index += 2;
        name = tokens.get(index).filter(|token| token.is_name())?;
    }
    Some(lowercase(name))
}
