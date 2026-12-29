//! Errors found in a script before it runs, for the editor to underline.
//!
//! The rule above all: no false errors. A mark on valid SQL teaches the user to ignore the marks, so every
//! check gives up at the first doubt. Two kinds of errors are found:
//!
//! - Syntax errors that are certain on every engine (`syntax`): an unclosed string, quoted name or comment,
//!   parentheses that do not pair up, a statement that starts with no statement keyword.
//! - Names the catalog does not have (`resolve`): tables, schemas, columns and qualifiers of queries and row
//!   changes, resolved through CTEs, subqueries, aliases and joins (`parser`).
//!
//! Statements are cut by the splitter and lexed with its rules, so the editor, the run and the analysis
//! always agree on where statements end and what is a string, a comment or a name. Engine differences live
//! in `rules`, on top of the splitter's dialects.

mod catalog;
mod declarations;
mod dml;
mod expressions;
mod facts;
mod from_list;
mod lexer;
mod parser;
mod resolve;
mod rules;
mod select;
mod syntax;
mod types;

#[cfg(test)]
mod tests;

use crate::domain::EngineKind;
use crate::sql::{Utf16Converter, Utf16Span, splitter};

use catalog::CatalogIndex;
use declarations::Declarations;
use lexer::{Kind, Lexed, lex};
use resolve::Resolver;
pub(in crate::sql) use rules::Rules;
use syntax::Finding;

pub use types::{Catalog, CatalogTable, ScriptCheck, SqlDiagnostic, SqlProblem, TableColumns};

/// The errors of `script`. Without a catalog only syntax is checked.
pub fn check_script(engine: EngineKind, script: &str, catalog: Option<&Catalog>) -> ScriptCheck {
    super::syntax(engine).check_script(script, catalog)
}

pub(in crate::sql) fn check<R: Rules>(
    rules: &R,
    script: &str,
    catalog: Option<&Catalog>,
) -> ScriptCheck {
    let mut findings: Vec<Finding> = Vec::new();
    let mut queries = Vec::new();
    let mut declared = Declarations::default();
    let mut path_changed = false;
    for span in splitter::split(rules, script) {
        let lexed = lex(rules, script, span.start, span.end);
        let syntax = syntax::check(&lexed);
        let clean = syntax.is_empty() && !lexed.has_executable_comment;
        findings.extend(syntax);
        path_changed |= changes_path(&lexed);
        let facts = clean
            .then(|| parser::parse_statement(rules, &lexed.tokens).ok())
            .flatten();
        match facts {
            Some(facts) => queries.push(facts),
            None => declared.add(&lexed),
        }
        if copies_from_input(&lexed) {
            // What follows is data, not SQL.
            break;
        }
    }
    let mut columns_needed = Vec::new();
    if let Some(catalog) = catalog {
        let index = CatalogIndex::new(catalog);
        let mut resolver = Resolver {
            rules,
            catalog: &index,
            declared: &declared,
            path_changed,
            findings: Vec::new(),
            needed: Vec::new(),
        };
        for facts in &queries {
            resolver.check(facts);
        }
        findings.extend(resolver.findings);
        columns_needed = resolver.needed;
    }
    findings.sort_by_key(|(start, ..)| *start);
    let mut converter = Utf16Converter::new(script);
    let diagnostics = findings
        .into_iter()
        .map(|(start, end, problem)| SqlDiagnostic {
            span: Utf16Span {
                start: converter.to_utf16(start),
                end: converter.to_utf16(end),
            },
            problem,
        })
        .collect();
    ScriptCheck {
        diagnostics,
        columns_needed,
    }
}

/// `USE db`, `SET search_path ...`, `SET SCHEMA ...` or `ATTACH ...`: unqualified names may then point to
/// tables in any schema.
fn changes_path(lexed: &Lexed) -> bool {
    let tokens = &lexed.tokens;
    let Some(first) = tokens.first() else {
        return false;
    };
    if first.is_word("use") || first.is_word("attach") {
        return true;
    }
    first.is_word("set")
        && tokens
            .iter()
            .skip(1)
            .take(3)
            .any(|token| token.is_word("search_path") || token.is_word("schema"))
}

/// `COPY ... FROM STDIN`: the lines after it are rows for the server, not statements.
fn copies_from_input(lexed: &Lexed) -> bool {
    let tokens = &lexed.tokens;
    tokens.first().is_some_and(|first| first.is_word("copy"))
        && tokens
            .iter()
            .any(|token| token.kind == Kind::Word && token.is_word("stdin"))
}
