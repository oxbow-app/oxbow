//! Column references in expressions.
//!
//! A qualified name (`o.total`) is a column reference wherever it is not a function or a type. A bare word is
//! one only where nothing else can be: between operators, commas and clause words, at the top level of the
//! expression or inside plain parentheses, never inside a function call (where `YEAR`, `DAY` or `CHAR` are
//! arguments that name no column). Everything else is left alone: a missed check costs nothing, a false error
//! costs trust.

use super::facts::ColumnFact;
use super::lexer::Kind;
use super::parser::{Parse, Parser, Slice};
use super::rules::Rules;

/// Words after which a bare word is an operand, and after which a `(` groups instead of calling.
const OPERAND_AFTER_WORDS: &[&str] = &[
    "and", "by", "else", "having", "not", "on", "or", "select", "then", "when", "where",
];

/// Punctuation after which a bare word is an operand, and after which a `(` groups instead of calling.
const OPERAND_AFTER_PUNCT: &[u8] = b",(=<>+-*/%|!";

/// Words that may follow an operand.
const OPERAND_BEFORE_WORDS: &[&str] = &[
    "and", "as", "asc", "between", "collate", "desc", "else", "end", "glob", "ilike", "in", "is",
    "like", "not", "nulls", "or", "regexp", "rlike", "similar", "then", "when",
];

/// Punctuation that may follow an operand.
const OPERAND_BEFORE_PUNCT: &[u8] = b",)=<>+-*/%|!:";

/// Words that stand alone in an operand's place without naming a column.
const NOT_COLUMNS: &[&str] = &[
    "all",
    "any",
    "case",
    "current_catalog",
    "current_date",
    "current_role",
    "current_schema",
    "current_time",
    "current_timestamp",
    "current_user",
    "default",
    "distinct",
    "excluded",
    "exists",
    "false",
    "localtime",
    "localtimestamp",
    "new",
    "not",
    "null",
    "old",
    "session_user",
    "some",
    "system_user",
    "true",
    "unknown",
    "user",
    "utc_date",
    "utc_time",
    "utc_timestamp",
];

/// Words before a name that make it a type, a collation or a variable rather than a column.
const NOT_A_COLUMN_AFTER: &[&str] = &["as", "collate"];

impl<R: Rules> Parser<'_, R> {
    /// Records the column references of the expression in `slice`, and parses its subqueries in scopes under
    /// `scope`.
    pub(super) fn expression(&mut self, slice: Slice, scope: usize) -> Parse<()> {
        // For each open parenthesis: where it closes and whether it only groups (not a call).
        let mut open: Vec<(usize, bool)> = Vec::new();
        let mut index = slice.from;
        while index < slice.to {
            while open.last().is_some_and(|(close, _)| *close < index) {
                open.pop();
            }
            if self.is_punct(index, b'(') {
                let close = self.close_of(index)?;
                if self.starts_query(index + 1) {
                    self.query(Slice::new(index + 1, close), Some(scope))?;
                    index = close + 1;
                    continue;
                }
                open.push((close, self.operand_follows(index, slice)));
                index += 1;
                continue;
            }
            if !self.is_name(index) || self.follows_dot(index) {
                index += 1;
                continue;
            }
            let next = self.reference(index, slice, scope, open.iter().all(|(_, groups)| *groups));
            index = next;
        }
        Ok(())
    }

    /// The name or dotted name at `index`: records it when it is a column reference and returns the index
    /// after it.
    fn reference(&mut self, index: usize, slice: Slice, scope: usize, top_level: bool) -> usize {
        let (parts, next) = self.dotted(index);
        if parts.is_empty() {
            return next;
        }
        if self.is_punct(next, b'(') || self.names_no_column(index) {
            return next;
        }
        if parts.len() == 1 {
            let operand = top_level
                && self.operand_follows(index, slice)
                && self.operand_precedes(next, slice);
            if operand {
                self.unqualified_column(index, scope);
            }
            return next;
        }
        if parts.len() > 3 {
            return next;
        }
        let (name_index, qualifier) = parts.split_last().unwrap_or((&index, &[]));
        let name = if self.is_punct(*name_index, b'*') {
            "*".to_owned()
        } else {
            self.value(*name_index)
        };
        let qualifier_end = qualifier
            .last()
            .and_then(|&at| self.token(at))
            .map_or(0, |token| token.end);
        let (start, end) = self.bounds(index, next);
        self.facts.columns.push(ColumnFact {
            qualifier: qualifier.iter().map(|&at| self.value(at)).collect(),
            qualifier_end,
            name,
            start,
            end,
            scope,
        });
        next
    }

    /// Records the bare name at `index` as a column of `scope`, unless it is a keyword that names none or a
    /// double-quoted text the engine may read as a string.
    pub(super) fn unqualified_column(&mut self, index: usize, scope: usize) {
        let Some(token) = self.token(index) else {
            return;
        };
        if token.kind == Kind::Word && NOT_COLUMNS.iter().any(|word| token.is_word(word)) {
            return;
        }
        if token.kind == (Kind::Name { quote: b'"' }) && self.rules.double_quoted_may_be_text() {
            return;
        }
        self.facts.columns.push(ColumnFact {
            qualifier: Vec::new(),
            qualifier_end: token.start,
            name: token.value.clone(),
            start: token.start,
            end: token.end,
            scope,
        });
    }

    /// Names joined by dots from `index` (`a.b.c`, `t.*`): their token indices and the index after them.
    fn dotted(&self, index: usize) -> (Vec<usize>, usize) {
        let mut parts = vec![index];
        let mut at = index + 1;
        while self.adjacent_dot(at) {
            let part = at + 1;
            if self.is_name(part) {
                parts.push(part);
                at = part + 1;
                continue;
            }
            if self.is_punct(part, b'*') {
                parts.push(part);
                return (parts, part + 1);
            }
            // `a.` followed by something else (`OPERATOR(pg_catalog.+)`): not a reference.
            return (vec![], part);
        }
        (parts, at)
    }

    /// A `.` at `index` touching the token before it.
    fn adjacent_dot(&self, index: usize) -> bool {
        self.is_punct(index, b'.')
            && index
                .checked_sub(1)
                .and_then(|before| self.token(before))
                .zip(self.token(index))
                .is_some_and(|(before, dot)| before.end == dot.start)
    }

    /// Whether the name at `index` comes right after a `.`: a field of something already seen
    /// (`(row).field`).
    fn follows_dot(&self, index: usize) -> bool {
        index > 0 && self.is_punct(index - 1, b'.')
    }

    /// Whether what comes before `index` makes it a type (`AS int`, `::int`), a collation or a variable
    /// (`@x`, `:name`).
    fn names_no_column(&self, index: usize) -> bool {
        let Some(before) = index.checked_sub(1).and_then(|at| self.token(at)) else {
            return false;
        };
        match before.kind {
            Kind::Punct(byte) => matches!(byte, b':' | b'@' | b'?' | b'$' | b'&'),
            Kind::Word => NOT_A_COLUMN_AFTER.iter().any(|word| before.is_word(word)),
            _ => false,
        }
    }

    /// Whether the token before `index` (within `slice`) leaves room for an operand: an operator, a comma,
    /// an opening parenthesis or a clause word, or nothing.
    fn operand_follows(&self, index: usize, slice: Slice) -> bool {
        if index <= slice.from {
            return true;
        }
        let Some(before) = self.token(index - 1) else {
            return true;
        };
        match before.kind {
            Kind::Punct(byte) => OPERAND_AFTER_PUNCT.contains(&byte),
            Kind::Word => OPERAND_AFTER_WORDS.iter().any(|word| before.is_word(word)),
            _ => false,
        }
    }

    /// Whether the token at `index` (within `slice`) may follow an operand: an operator, a comma, a closing
    /// parenthesis or a clause word, or nothing.
    fn operand_precedes(&self, index: usize, slice: Slice) -> bool {
        if index >= slice.to {
            return true;
        }
        let Some(after) = self.token(index) else {
            return true;
        };
        match after.kind {
            Kind::Punct(byte) => OPERAND_BEFORE_PUNCT.contains(&byte),
            Kind::Word => OPERAND_BEFORE_WORDS.iter().any(|word| after.is_word(word)),
            _ => false,
        }
    }

    /// The byte offsets the tokens `from..to` cover.
    fn bounds(&self, from: usize, to: usize) -> (usize, usize) {
        let start = self.token(from).map_or(0, |token| token.start);
        let end = to
            .checked_sub(1)
            .and_then(|last| self.token(last))
            .map_or(start, |token| token.end);
        (start, end)
    }
}
