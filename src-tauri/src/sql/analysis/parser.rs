//! A forgiving parser for queries (`SELECT`, `WITH`, `INSERT`, `UPDATE`, `DELETE`): it does not validate the
//! grammar, it only learns which names a statement uses and which tables, aliases, CTEs and subqueries they
//! may come from. Whatever it does not understand either gives up on the statement (`Unsupported`) or marks
//! the scope incomplete, so a doubt never becomes an error. `from_list`, `expressions` and `dml` hold the rest
//! of it.

use super::facts::{Facts, Source};
use super::from_list::renamed;
use super::lexer::{Kind, Token};
use super::rules::Rules;

/// The statement uses something the parser does not follow; nothing in it is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Unsupported;

pub(super) type Parse<T> = Result<T, Unsupported>;

/// A run of tokens: indices `from..to` into the statement's tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Slice {
    pub(super) from: usize,
    pub(super) to: usize,
}

impl Slice {
    pub(super) fn new(from: usize, to: usize) -> Self {
        Self { from, to }
    }

    pub(super) fn len(self) -> usize {
        self.to.saturating_sub(self.from)
    }
}

/// Set operators that join two `SELECT`s.
const SET_OPERATORS: [&str; 4] = ["union", "intersect", "except", "minus"];

/// The facts of one statement, or `Unsupported` when it is no query this parser follows.
pub(super) fn parse_statement<R: Rules>(rules: &R, tokens: &[Token]) -> Parse<Facts> {
    let mut parser = Parser {
        rules,
        tokens,
        facts: Facts::default(),
        ctes: Vec::new(),
    };
    if !parser.starts_query(0) && !parser.starts_change(0) {
        return Err(Unsupported);
    }
    parser.query(Slice::new(0, tokens.len()), None)?;
    Ok(parser.facts)
}

pub(super) struct Parser<'a, R: Rules> {
    pub(super) rules: &'a R,
    pub(super) tokens: &'a [Token],
    pub(super) facts: Facts,
    /// The CTEs in reach, innermost last: lowercase name and columns, when known.
    pub(super) ctes: Vec<(String, Option<Vec<String>>)>,
}

impl<R: Rules> Parser<'_, R> {
    pub(super) fn token(&self, index: usize) -> Option<&Token> {
        self.tokens.get(index)
    }

    pub(super) fn is_word(&self, index: usize, keyword: &str) -> bool {
        self.token(index)
            .is_some_and(|token| token.is_word(keyword))
    }

    pub(super) fn is_any_word(&self, index: usize, keywords: &[&str]) -> bool {
        keywords.iter().any(|keyword| self.is_word(index, keyword))
    }

    pub(super) fn is_punct(&self, index: usize, byte: u8) -> bool {
        self.token(index).is_some_and(|token| token.is_punct(byte))
    }

    pub(super) fn is_name(&self, index: usize) -> bool {
        self.token(index).is_some_and(Token::is_name)
    }

    /// The `)` that closes the `(` at `open`.
    pub(super) fn close_of(&self, open: usize) -> Parse<usize> {
        let mut depth = 0usize;
        for (index, token) in self.tokens.iter().enumerate().skip(open) {
            match token.kind {
                Kind::Punct(b'(') => depth += 1,
                Kind::Punct(b')') => {
                    depth = depth.checked_sub(1).ok_or(Unsupported)?;
                    if depth == 0 {
                        return Ok(index);
                    }
                }
                _ => {}
            }
        }
        Err(Unsupported)
    }

    /// The index after the token at `index`, jumping over a whole parenthesized group.
    pub(super) fn step(&self, index: usize) -> Parse<usize> {
        if self.is_punct(index, b'(') {
            return Ok(self.close_of(index)? + 1);
        }
        Ok(index + 1)
    }

    /// The first index in `slice`, outside parentheses, where `found` holds.
    pub(super) fn find(&self, slice: Slice, found: impl Fn(usize) -> bool) -> Parse<Option<usize>> {
        let mut index = slice.from;
        while index < slice.to {
            if found(index) {
                return Ok(Some(index));
            }
            index = self.step(index)?;
        }
        Ok(None)
    }

    /// `slice` cut at every top-level comma.
    pub(super) fn split_commas(&self, slice: Slice) -> Parse<Vec<Slice>> {
        let mut items = Vec::new();
        let mut from = slice.from;
        let mut index = slice.from;
        while index < slice.to {
            if self.is_punct(index, b',') {
                items.push(Slice::new(from, index));
                from = index + 1;
            }
            index = self.step(index)?;
        }
        items.push(Slice::new(from, slice.to));
        Ok(items)
    }

    /// Whether a query starts at `index`: `SELECT`, `WITH`, `VALUES`, `TABLE` or a parenthesized query.
    pub(super) fn starts_query(&self, index: usize) -> bool {
        if self.is_punct(index, b'(') {
            return self.starts_query(index + 1);
        }
        self.is_any_word(index, &["select", "with", "values", "table"])
    }

    fn starts_change(&self, index: usize) -> bool {
        self.is_any_word(index, &["insert", "replace", "update", "delete"])
    }

    /// The columns of the CTE `name` in reach: `None` when there is none, `Some(None)` when its columns are
    /// not known.
    pub(super) fn cte(&self, name: &str) -> Option<Option<Vec<String>>> {
        let name = name.to_lowercase();
        self.ctes
            .iter()
            .rev()
            .find(|(cte, _)| *cte == name)
            .map(|(_, columns)| columns.clone())
    }

    /// A query or row change in `slice`, with its scopes under `parent`. Returns its output columns when they
    /// are certain.
    pub(super) fn query(
        &mut self,
        slice: Slice,
        parent: Option<usize>,
    ) -> Parse<Option<Vec<String>>> {
        let in_reach = self.ctes.len();
        let mut from = slice.from;
        if self.is_word(from, "with") {
            from = self.with_clause(Slice::new(from + 1, slice.to), parent)?;
        }
        let body = Slice::new(from, slice.to);
        let columns = if self.starts_query(from) {
            self.set_expression(body, parent)
        } else if self.is_any_word(from, &["insert", "replace"]) {
            self.insert(body, parent).map(|()| None)
        } else if self.is_word(from, "update") {
            self.update(body, parent).map(|()| None)
        } else if self.is_word(from, "delete") {
            self.delete(body, parent).map(|()| None)
        } else {
            Err(Unsupported)
        };
        self.ctes.truncate(in_reach);
        columns
    }

    /// `[RECURSIVE] name [(columns)] AS [[NOT] MATERIALIZED] (query), ...`: puts each CTE in reach and returns
    /// where the main statement starts.
    fn with_clause(&mut self, slice: Slice, parent: Option<usize>) -> Parse<usize> {
        let mut index = slice.from;
        if self.is_word(index, "recursive") {
            index += 1;
        }
        loop {
            let name = self
                .token(index)
                .filter(|token| token.is_name())
                .ok_or(Unsupported)?;
            let name = name.value.to_lowercase();
            index += 1;
            let mut listed = None;
            if self.is_punct(index, b'(') {
                let close = self.close_of(index)?;
                listed = Some(self.name_list(Slice::new(index + 1, close))?);
                index = close + 1;
            }
            if !self.is_word(index, "as") {
                return Err(Unsupported);
            }
            index += 1;
            if self.is_word(index, "not") {
                index += 1;
            }
            if self.is_word(index, "materialized") {
                index += 1;
            }
            if !self.is_punct(index, b'(') {
                return Err(Unsupported);
            }
            let close = self.close_of(index)?;
            // In reach of its own body, for recursive CTEs.
            self.ctes.push((name.clone(), listed.clone()));
            let inferred = self.query(Slice::new(index + 1, close), parent)?;
            if let Some(entry) = self.ctes.iter_mut().rev().find(|(cte, _)| *cte == name) {
                entry.1 = renamed(listed, inferred);
            }
            index = close + 1;
            if !self.is_punct(index, b',') {
                return Ok(index);
            }
            index += 1;
        }
    }

    /// The first name of each comma-separated item: `(a, b int)` gives `a, b`.
    pub(super) fn name_list(&self, slice: Slice) -> Parse<Vec<String>> {
        self.split_commas(slice)?
            .into_iter()
            .map(|item| {
                self.token(item.from)
                    .filter(|token| item.from < item.to && token.is_name())
                    .map(|token| token.value.clone())
                    .ok_or(Unsupported)
            })
            .collect()
    }

    /// `SELECT ... UNION SELECT ...`, each branch in its own scope. The columns are the first branch's.
    fn set_expression(
        &mut self,
        slice: Slice,
        parent: Option<usize>,
    ) -> Parse<Option<Vec<String>>> {
        let mut branches = Vec::new();
        let mut from = slice.from;
        let mut index = slice.from;
        while index < slice.to {
            if self.is_any_word(index, &SET_OPERATORS) {
                branches.push(Slice::new(from, index));
                index += 1;
                if self.is_any_word(index, &["all", "distinct"]) {
                    index += 1;
                }
                from = index;
                continue;
            }
            index = self.step(index)?;
        }
        branches.push(Slice::new(from, slice.to));
        let compound = branches.len() > 1;
        let mut columns = None;
        for (position, branch) in branches.into_iter().enumerate() {
            let branch_columns = self.branch(branch, parent, compound)?;
            if position == 0 {
                columns = branch_columns;
            }
        }
        Ok(columns)
    }

    /// One branch of a set expression. In a compound query the trailing `ORDER BY` sorts the whole result, by
    /// output names, so it is not checked against the branch's tables.
    fn branch(
        &mut self,
        slice: Slice,
        parent: Option<usize>,
        compound: bool,
    ) -> Parse<Option<Vec<String>>> {
        let first = slice.from;
        if self.is_punct(first, b'(') {
            let close = self.close_of(first)?;
            return self.query(Slice::new(first + 1, close), parent);
        }
        if self.is_word(first, "select") {
            return self.select(slice, parent, compound);
        }
        if self.is_word(first, "values") {
            return Ok(None);
        }
        if self.is_word(first, "table") {
            return self.table_statement(slice);
        }
        Err(Unsupported)
    }

    /// `TABLE name`: the whole table.
    fn table_statement(&mut self, slice: Slice) -> Parse<Option<Vec<String>>> {
        let scope = self.facts.open_scope(None);
        let next =
            self.source_item(Slice::new(slice.from + 1, slice.to), scope, &mut Vec::new())?;
        if next.is_none() {
            return Err(Unsupported);
        }
        let columns = match self.facts.scopes[scope].sources.first() {
            Some(Source::Derived { columns, .. }) => columns.clone(),
            _ => None,
        };
        Ok(columns)
    }
}
