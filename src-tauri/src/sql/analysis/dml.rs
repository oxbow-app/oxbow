//! `INSERT`, `UPDATE` and `DELETE`: the table they change, the columns they name and the queries inside.

use super::parser::{Parse, Parser, Slice, Unsupported};
use super::rules::Rules;

/// Words between `INSERT` and the table that change how it runs (MySQL, SQLite's `OR REPLACE`).
const INSERT_MODIFIERS: &[&str] = &[
    "low_priority",
    "delayed",
    "high_priority",
    "ignore",
    "or",
    "replace",
    "rollback",
    "abort",
    "fail",
];

/// Clauses that end the `SET` list of an `UPDATE`, or the table list of a `DELETE`.
const CHANGE_CLAUSES: &[&str] = &["from", "where", "returning", "order", "limit", "using"];

impl<R: Rules> Parser<'_, R> {
    /// `INSERT [INTO] table [(columns)] {query | VALUES ... | SET ...} [ON CONFLICT ...] [RETURNING ...]`.
    /// The conflict clauses (`ON CONFLICT`, `ON DUPLICATE KEY UPDATE`) are not checked.
    pub(super) fn insert(&mut self, slice: Slice, parent: Option<usize>) -> Parse<()> {
        let mut index = slice.from + 1;
        while self.is_any_word(index, INSERT_MODIFIERS) {
            index += 1;
        }
        if self.is_word(index, "into") {
            index += 1;
        }
        let (parts, next) = self.qualified_name(index, 3).ok_or(Unsupported)?;
        index = next;
        let mut alias = None;
        if self.is_word(index, "as") && self.is_name(index + 1) {
            alias = Some(self.value(index + 1));
            index += 2;
        }
        if self.is_word(index, "partition") && self.is_punct(index + 1, b'(') {
            index = self.close_of(index + 1)? + 1;
        }
        // The target alone: its columns are the only ones the column list and `SET` may name.
        let target = self.facts.open_scope(None);
        self.add_table(target, &parts, alias, None);
        if self.is_punct(index, b'(') && !self.starts_query(index + 1) {
            let close = self.close_of(index)?;
            self.column_list(Slice::new(index + 1, close), target)?;
            index = close + 1;
        }
        let rest = Slice::new(index, slice.to);
        let conflict = self.find(rest, |at| {
            self.is_word(at, "on") && self.is_any_word(at + 1, &["conflict", "duplicate"])
        })?;
        let returning = self.find(rest, |at| self.is_word(at, "returning"))?;
        let body_end = [conflict, returning]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(slice.to);
        let body = Slice::new(index, body_end);
        if self.is_word(body.from, "set") {
            self.set_list(Slice::new(body.from + 1, body.to), target)?;
        } else if self.starts_query(body.from) && !self.is_word(body.from, "values") {
            self.query(body, parent)?;
        }
        if let Some(returning) = returning {
            let end = conflict.filter(|&at| at > returning).unwrap_or(slice.to);
            self.expression(Slice::new(returning + 1, end), target)?;
        }
        Ok(())
    }

    /// `UPDATE tables SET column = value, ... [FROM ...] [WHERE ...] [RETURNING ...]`.
    pub(super) fn update(&mut self, slice: Slice, parent: Option<usize>) -> Parse<()> {
        let mut index = slice.from + 1;
        loop {
            if self.is_any_word(index, &["low_priority", "ignore"]) {
                index += 1;
            } else if self.is_word(index, "or") {
                index += 2;
            } else {
                break;
            }
        }
        let scope = self.facts.open_scope(parent);
        let set = self
            .find(Slice::new(index, slice.to), |at| self.is_word(at, "set"))?
            .ok_or(Unsupported)?;
        self.sources(Slice::new(index, set), scope)?;
        let clauses = self.change_clauses(Slice::new(set + 1, slice.to))?;
        let set_end = clauses.first().map_or(slice.to, |(_, start, _)| *start);
        if let Some((_, start, end)) = clauses.iter().find(|(keyword, ..)| keyword == "from") {
            self.sources(Slice::new(start + 1, *end), scope)?;
        }
        self.set_list(Slice::new(set + 1, set_end), scope)?;
        self.change_conditions(&clauses, scope)
    }

    /// `DELETE FROM tables [USING tables] [WHERE ...]`, or MySQL's `DELETE t1, t2 FROM tables ...`.
    pub(super) fn delete(&mut self, slice: Slice, parent: Option<usize>) -> Parse<()> {
        let mut index = slice.from + 1;
        while self.is_any_word(index, &["low_priority", "quick", "ignore"]) {
            index += 1;
        }
        let scope = self.facts.open_scope(parent);
        if !self.is_word(index, "from") {
            // The names before `FROM` refer to the tables after it.
            index = self
                .find(Slice::new(index, slice.to), |at| self.is_word(at, "from"))?
                .ok_or(Unsupported)?;
        }
        let clauses = self.change_clauses(Slice::new(index + 1, slice.to))?;
        let targets = Slice::new(
            index + 1,
            clauses.first().map_or(slice.to, |(_, start, _)| *start),
        );
        let using = clauses.iter().find(|(keyword, ..)| keyword == "using");
        if using.is_none() || self.rules.delete_targets_are_tables_with_using() {
            self.sources(targets, scope)?;
        }
        if let Some((_, start, end)) = using {
            self.sources(Slice::new(start + 1, *end), scope)?;
        }
        self.change_conditions(&clauses, scope)
    }

    /// The `WHERE`, `RETURNING` and `ORDER BY` of a row change.
    fn change_conditions(&mut self, clauses: &[(String, usize, usize)], scope: usize) -> Parse<()> {
        for (keyword, start, end) in clauses {
            match keyword.as_str() {
                "where" | "returning" => self.expression(Slice::new(start + 1, *end), scope)?,
                "order" if self.is_word(start + 1, "by") => {
                    self.expression(Slice::new(start + 2, *end), scope)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The top-level clauses of a row change in `slice`: keyword, start, end.
    fn change_clauses(&self, slice: Slice) -> Parse<Vec<(String, usize, usize)>> {
        let mut starts = Vec::new();
        let mut index = slice.from;
        while index < slice.to {
            // `IS [NOT] DISTINCT FROM` compares; it starts no clause.
            let compares = index > 0 && self.is_word(index - 1, "distinct");
            if self.is_any_word(index, CHANGE_CLAUSES) && !compares {
                starts.push((self.value(index).to_lowercase(), index));
            }
            index = self.step(index)?;
        }
        let ends = starts
            .iter()
            .skip(1)
            .map(|(_, start)| *start)
            .chain([slice.to]);
        Ok(starts
            .iter()
            .zip(ends)
            .map(|((keyword, start), end)| (keyword.clone(), *start, end))
            .collect())
    }

    /// `column = value, (a, b) = (...)`: the bare column names are checked against `scope`, the values are
    /// expressions. A dotted target (`t.c`, or a PostgreSQL composite field) is left alone.
    fn set_list(&mut self, slice: Slice, scope: usize) -> Parse<()> {
        for item in self.split_commas(slice)? {
            let Some(equals) = self.find(item, |at| self.is_punct(at, b'='))? else {
                continue;
            };
            let target = Slice::new(item.from, equals);
            if target.len() == 1 && self.is_name(target.from) {
                self.unqualified_column(target.from, scope);
            } else if self.is_punct(target.from, b'(') && self.is_punct(equals - 1, b')') {
                self.column_list(Slice::new(target.from + 1, equals - 1), scope)?;
            }
            self.expression(Slice::new(equals + 1, item.to), scope)?;
        }
        Ok(())
    }

    /// `a, b, c` as columns of `scope`, when every item is one bare name.
    fn column_list(&mut self, slice: Slice, scope: usize) -> Parse<()> {
        let items = self.split_commas(slice)?;
        if items
            .iter()
            .any(|item| item.len() != 1 || !self.is_name(item.from))
        {
            return Ok(());
        }
        for item in items {
            self.unqualified_column(item.from, scope);
        }
        Ok(())
    }
}
