//! `FROM` lists: tables, subqueries, functions and joins, each with its alias.

use super::facts::{Source, TableFact};
use super::parser::{Parse, Parser, Slice};
use super::rules::Rules;

/// Words that end a table reference, so they are never read as its alias (`FROM orders WHERE ...`).
const NOT_AN_ALIAS: &[&str] = &[
    "and",
    "apply",
    "as",
    "cross",
    "do",
    "else",
    "end",
    "except",
    "fetch",
    "for",
    "force",
    "from",
    "full",
    "group",
    "having",
    "ignore",
    "indexed",
    "inner",
    "intersect",
    "into",
    "join",
    "lateral",
    "left",
    "limit",
    "lock",
    "minus",
    "natural",
    "not",
    "offset",
    "on",
    "or",
    "order",
    "outer",
    "partition",
    "procedure",
    "qualify",
    "returning",
    "right",
    "select",
    "set",
    "straight_join",
    "tablesample",
    "then",
    "union",
    "use",
    "using",
    "values",
    "when",
    "where",
    "window",
    "with",
];

/// Words that may start a join; followed by `(` they are functions (`LEFT(name, 2)`).
const JOIN_WORDS: &[&str] = &[
    "natural",
    "inner",
    "cross",
    "left",
    "right",
    "full",
    "outer",
    "join",
    "straight_join",
];

/// A name a `FROM` item gives: its alias and the column names listed after it.
struct Alias {
    name: Option<String>,
    columns: Option<Vec<String>>,
    next: usize,
}

impl<R: Rules> Parser<'_, R> {
    /// Adds the sources of a `FROM` list to `scope` and checks its join conditions. Anything not understood
    /// leaves the scope incomplete.
    pub(super) fn sources(&mut self, slice: Slice, scope: usize) -> Parse<()> {
        let mut conditions = Vec::new();
        if !self.source_items(slice, scope, &mut conditions)? {
            self.facts.scopes[scope].complete = false;
        }
        for condition in conditions {
            self.expression(condition, scope)?;
        }
        Ok(())
    }

    /// The items of `slice`, joined by commas or joins. False when something in it was not understood.
    /// `ON` conditions are collected so they are checked once every source is known.
    fn source_items(
        &mut self,
        slice: Slice,
        scope: usize,
        conditions: &mut Vec<Slice>,
    ) -> Parse<bool> {
        let mut index = slice.from;
        loop {
            let Some(next) = self.source_item(Slice::new(index, slice.to), scope, conditions)?
            else {
                return Ok(false);
            };
            let Some(next) = self.join_condition(Slice::new(next, slice.to), scope, conditions)?
            else {
                return Ok(false);
            };
            index = next;
            if index >= slice.to {
                return Ok(true);
            }
            if self.is_punct(index, b',') {
                index += 1;
                continue;
            }
            match self.join(index) {
                Some(next) => index = next,
                None => return Ok(false),
            }
        }
    }

    /// The index after a join keyword sequence at `index` (`LEFT OUTER JOIN`), if one starts there.
    fn join(&self, index: usize) -> Option<usize> {
        let mut next = index;
        while self.is_any_word(
            next,
            &[
                "natural", "inner", "cross", "left", "right", "full", "outer",
            ],
        ) {
            next += 1;
        }
        self.is_any_word(next, &["join", "straight_join"])
            .then_some(next + 1)
    }

    /// `ON condition` or `USING (columns)` after a joined item; returns where the next item may start, or
    /// `None` when what follows is not understood.
    fn join_condition(
        &mut self,
        slice: Slice,
        scope: usize,
        conditions: &mut Vec<Slice>,
    ) -> Parse<Option<usize>> {
        let index = slice.from;
        if self.is_word(index, "on") {
            let end = self
                .find(Slice::new(index + 1, slice.to), |at| {
                    self.is_punct(at, b',')
                        || (self.is_any_word(at, JOIN_WORDS) && !self.is_punct(at + 1, b'('))
                })?
                .unwrap_or(slice.to);
            conditions.push(Slice::new(index + 1, end));
            return Ok(Some(end));
        }
        if !self.is_word(index, "using") {
            return Ok(Some(index));
        }
        if !self.is_punct(index + 1, b'(') {
            return Ok(None);
        }
        let close = self.close_of(index + 1)?;
        self.using_columns(Slice::new(index + 2, close), scope)?;
        let mut next = close + 1;
        // `USING (id) AS j` (PostgreSQL) names the join.
        if self.is_word(next, "as") && self.is_name(next + 1) {
            next += 2;
        }
        Ok(Some(next))
    }

    /// The columns of `USING (...)` must be in the table just joined: they are checked against it alone.
    fn using_columns(&mut self, slice: Slice, scope: usize) -> Parse<()> {
        let Some(joined) = self.facts.scopes[scope].sources.last().cloned() else {
            return Ok(());
        };
        let names = self.split_commas(slice)?;
        if names
            .iter()
            .any(|item| item.len() != 1 || !self.is_name(item.from))
        {
            return Ok(());
        }
        let using = self.facts.open_scope(None);
        self.facts.scopes[using].sources.push(joined);
        for item in names {
            self.unqualified_column(item.from, using);
        }
        Ok(())
    }

    /// One `FROM` item at the start of `slice`: returns where it ends, or `None` when it is not understood.
    pub(super) fn source_item(
        &mut self,
        slice: Slice,
        scope: usize,
        conditions: &mut Vec<Slice>,
    ) -> Parse<Option<usize>> {
        let mut index = slice.from;
        while self.is_any_word(index, &["lateral", "only"]) {
            index += 1;
        }
        if index >= slice.to {
            return Ok(None);
        }
        if self.is_punct(index, b'(') {
            return self.parenthesized_item(Slice::new(index, slice.to), scope, conditions);
        }
        let Some((parts, next)) = self.qualified_name(index, 3) else {
            return Ok(None);
        };
        if self.is_punct(next, b'(') {
            let close = self.close_of(next)?;
            let mut after = close + 1;
            if self.is_word(after, "with") && self.is_word(after + 1, "ordinality") {
                after += 2;
            }
            let alias = self.alias(after);
            // A function's columns depend on the function, and listed names may rename only some.
            let name = alias
                .name
                .or_else(|| parts.last().map(|&part| self.value(part)));
            self.add_source(
                scope,
                Source::Derived {
                    name,
                    columns: None,
                },
            );
            return Ok(Some(alias.next));
        }
        let mut after = next;
        if self.is_punct(after, b'*') {
            after += 1;
        }
        if self.is_word(after, "partition") && self.is_punct(after + 1, b'(') {
            after = self.close_of(after + 1)? + 1;
        }
        let alias = self.alias(after);
        let after = self.table_hints(alias.next)?;
        // Anything else after the name (`ROWS FROM (...)`, `FOR SYSTEM_TIME ...`) means it was not a table.
        if !self.item_ends(Slice::new(after, slice.to)) {
            return Ok(None);
        }
        self.add_table(scope, &parts, alias.name, alias.columns);
        Ok(Some(after))
    }

    /// Whether a `FROM` item may end where `slice` starts: at its end, a comma, a join or a join condition.
    fn item_ends(&self, slice: Slice) -> bool {
        let index = slice.from;
        index >= slice.to
            || self.is_punct(index, b',')
            || self.is_any_word(index, &["on", "using"])
            || self.join(index).is_some()
    }

    /// `(subquery) alias` or a parenthesized join `(a JOIN b ON ...)`.
    fn parenthesized_item(
        &mut self,
        slice: Slice,
        scope: usize,
        conditions: &mut Vec<Slice>,
    ) -> Parse<Option<usize>> {
        let open = slice.from;
        let close = self.close_of(open)?;
        let inner = Slice::new(open + 1, close);
        if self.starts_query(inner.from) {
            let inferred = self.query(inner, Some(scope))?;
            let alias = self.alias(close + 1);
            let columns = renamed(alias.columns, inferred);
            self.add_source(
                scope,
                Source::Derived {
                    name: alias.name,
                    columns,
                },
            );
            return Ok(Some(alias.next));
        }
        if !self.source_items(inner, scope, conditions)? {
            return Ok(None);
        }
        Ok(Some(self.alias(close + 1).next))
    }

    /// Index hints and samples after a table: `INDEXED BY i`, `NOT INDEXED` (SQLite), `USE INDEX (i)`,
    /// `FORCE KEY FOR JOIN (i), IGNORE INDEX (j)` (MySQL), `TABLESAMPLE SYSTEM (10) REPEATABLE (1)`.
    fn table_hints(&self, index: usize) -> Parse<usize> {
        let mut index = index;
        loop {
            if self.is_word(index, "indexed")
                && self.is_word(index + 1, "by")
                && self.is_name(index + 2)
            {
                index += 3;
            } else if self.is_word(index, "not") && self.is_word(index + 1, "indexed") {
                index += 2;
            } else if self.is_any_word(index, &["use", "force", "ignore"])
                && self.is_any_word(index + 1, &["index", "key"])
            {
                index += 2;
                if self.is_word(index, "for") {
                    index += if self.is_word(index + 1, "join") {
                        2
                    } else {
                        3
                    };
                }
                if self.is_punct(index, b'(') {
                    index = self.close_of(index)? + 1;
                }
                if self.is_punct(index, b',')
                    && self.is_any_word(index + 1, &["use", "force", "ignore"])
                {
                    index += 1;
                }
            } else if self.is_word(index, "tablesample") && self.is_punct(index + 2, b'(') {
                index = self.close_of(index + 2)? + 1;
                if self.is_word(index, "repeatable") && self.is_punct(index + 1, b'(') {
                    index = self.close_of(index + 1)? + 1;
                }
            } else {
                return Ok(index);
            }
        }
    }

    /// `[AS] alias [(columns)]` at `index`, if there is one.
    fn alias(&self, index: usize) -> Alias {
        let none = Alias {
            name: None,
            columns: None,
            next: index,
        };
        let explicit = self.is_word(index, "as");
        let at = if explicit { index + 1 } else { index };
        let Some(token) = self.token(at).filter(|token| token.is_name()) else {
            return none;
        };
        let keyword = NOT_AN_ALIAS.iter().any(|word| token.is_word(word));
        if keyword && !explicit {
            return none;
        }
        let name = Some(token.value.clone());
        let mut next = at + 1;
        let mut columns = None;
        if self.is_punct(next, b'(')
            && let Ok(close) = self.close_of(next)
        {
            columns = self.name_list(Slice::new(next + 1, close)).ok();
            next = close + 1;
        }
        Alias {
            name,
            columns,
            next,
        }
    }

    /// Up to `limit` names joined by dots at `index`: their token indices and where the name ends.
    pub(super) fn qualified_name(&self, index: usize, limit: usize) -> Option<(Vec<usize>, usize)> {
        let mut parts = Vec::new();
        let mut at = index;
        while self.is_name(at) && parts.len() < limit {
            parts.push(at);
            at += 1;
            if !(self.is_punct(at, b'.') && self.is_name(at + 1)) {
                return Some((parts, at));
            }
            at += 1;
        }
        None
    }

    pub(super) fn value(&self, index: usize) -> String {
        self.token(index)
            .map(|token| token.value.clone())
            .unwrap_or_default()
    }

    /// Records a table named by the tokens `parts` (`[catalog.][schema.]table`) as a source of `scope` and as
    /// a name to look for, unless it is a CTE in reach.
    pub(super) fn add_table(
        &mut self,
        scope: usize,
        parts: &[usize],
        alias: Option<String>,
        listed: Option<Vec<String>>,
    ) {
        let Some(&last) = parts.last() else {
            return;
        };
        let table = self.value(last);
        if parts.len() == 1
            && let Some(columns) = self.cte(&table)
        {
            let name = alias.or(Some(table));
            self.add_source(
                scope,
                Source::Derived {
                    name,
                    columns: renamed(listed, columns),
                },
            );
            return;
        }
        let schema = parts
            .len()
            .checked_sub(2)
            .and_then(|at| parts.get(at))
            .and_then(|&at| self.token(at))
            .map(|token| (token.value.clone(), token.start, token.end));
        let start = self.token(parts[0]).map_or(0, |token| token.start);
        let end = self.token(last).map_or(start, |token| token.end);
        self.facts.tables.push(TableFact {
            schema: schema.clone(),
            table: table.clone(),
            start,
            end,
        });
        let source = match listed {
            // Listed names rename the first columns; the rest keep names only the catalog knows.
            Some(_) => Source::Derived {
                name: alias.or(Some(table)),
                columns: None,
            },
            None => Source::Table {
                schema: schema.map(|(name, ..)| name),
                table,
                alias,
            },
        };
        self.add_source(scope, source);
    }

    pub(super) fn add_source(&mut self, scope: usize, source: Source) {
        self.facts.scopes[scope].sources.push(source);
    }
}

/// The columns of a subquery or CTE whose own columns are `inferred`, after an alias list renamed the first
/// ones: `(SELECT a, b) AS s(x)` has columns `x, b`. `None` when either side cannot be known.
pub(super) fn renamed(
    listed: Option<Vec<String>>,
    inferred: Option<Vec<String>>,
) -> Option<Vec<String>> {
    let Some(listed) = listed else {
        return inferred;
    };
    let inferred = inferred?;
    let rest = inferred.get(listed.len()..)?;
    Some(listed.iter().chain(rest).cloned().collect())
}
