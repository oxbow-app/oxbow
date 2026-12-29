//! One `SELECT`: its clauses, its select list and the names it outputs.

use super::lexer::Kind;
use super::parser::{Parse, Parser, Slice, Unsupported};
use super::rules::Rules;

/// Words that start a clause of a `SELECT` after its select list, whatever follows them.
const CLAUSES: [&str; 7] = [
    "from", "where", "having", "window", "qualify", "limit", "offset",
];

/// Words between `SELECT` and the first item that change how it runs, not what it reads.
const SELECT_MODIFIERS: [&str; 11] = [
    "all",
    "distinctrow",
    "high_priority",
    "straight_join",
    "sql_small_result",
    "sql_big_result",
    "sql_buffer_result",
    "sql_no_cache",
    "sql_cache",
    "sql_calc_found_rows",
    "top",
];

/// One select-list item: what to check, the name it outputs, whether that name is certain, and whether it is
/// an alias (a name other clauses may use instead of a column).
struct Item {
    expression: Slice,
    output: Option<String>,
    certain: bool,
    aliased: bool,
}

impl<R: Rules> Parser<'_, R> {
    /// A `SELECT` in its own scope under `parent`. `compound` says it is a branch of a `UNION` or the like.
    pub(super) fn select(
        &mut self,
        slice: Slice,
        parent: Option<usize>,
        compound: bool,
    ) -> Parse<Option<Vec<String>>> {
        let scope = self.facts.open_scope(parent);
        let mut clauses = self.clauses(Slice::new(slice.from + 1, slice.to))?;
        // A clause word before `FROM` is a column that happens to be named like one (`SELECT offset FROM t`).
        if let Some(from) = clauses.iter().position(|(keyword, ..)| keyword == "from") {
            clauses.drain(..from);
        }
        let list_end = clauses.first().map_or(slice.to, |(_, start, _)| *start);

        if let Some((_, start, end)) = clauses.iter().find(|(keyword, ..)| keyword == "from") {
            self.sources(Slice::new(start + 1, *end), scope)?;
        }
        let columns = self.select_list(Slice::new(slice.from + 1, list_end), scope)?;
        for (keyword, start, end) in &clauses {
            let content = Slice::new(start + 1, *end);
            match keyword.as_str() {
                "where" | "having" | "qualify" => self.expression(content, scope)?,
                "group" => self.expression(Slice::new(start + 2, *end), scope)?,
                "order" if !compound => {
                    self.expression(Slice::new(start + 2, *end), scope)?;
                }
                _ => {}
            }
        }
        Ok(columns)
    }

    /// The clauses after the select list: keyword (lowercase), where it is, where the clause ends. `INTO`
    /// makes a table or sets variables, so such a statement is not followed.
    fn clauses(&self, slice: Slice) -> Parse<Vec<(String, usize, usize)>> {
        let mut starts: Vec<(String, usize)> = Vec::new();
        let mut index = slice.from;
        while index < slice.to {
            if self.is_any_word(index, &["into", "procedure"]) {
                return Err(Unsupported);
            }
            if self.starts_clause(index) {
                let keyword = self.token(index).map(|token| token.value.to_lowercase());
                starts.push((keyword.unwrap_or_default(), index));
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

    /// Whether a clause starts at `index`. `GROUP`, `ORDER`, `FOR`, `FETCH` and `LOCK` also appear inside
    /// other syntax (`WITHIN GROUP (ORDER BY x)`), so they count only with the word that follows them.
    fn starts_clause(&self, index: usize) -> bool {
        let after = index + 1;
        if self.is_word(index, "from") {
            // `IS [NOT] DISTINCT FROM` compares and `ROWS FROM (...)` is a source; neither starts a clause.
            return index == 0 || !self.is_any_word(index - 1, &["distinct", "rows"]);
        }
        if self.is_any_word(index, &CLAUSES) {
            return true;
        }
        if self.is_any_word(index, &["group", "order"]) {
            return self.is_word(after, "by") && !(index > 0 && self.is_word(index - 1, "within"));
        }
        if self.is_word(index, "for") {
            return self.is_any_word(after, &["update", "share", "no", "key", "read"]);
        }
        if self.is_word(index, "fetch") {
            return self.is_any_word(after, &["first", "next"]);
        }
        self.is_word(index, "lock") && self.is_word(after, "in")
    }

    /// Checks the select list and records its output names in `scope`. Returns the output columns when every
    /// item names its column for sure.
    fn select_list(&mut self, slice: Slice, scope: usize) -> Parse<Option<Vec<String>>> {
        let mut from = slice.from;
        loop {
            if self.is_word(from, "distinct") {
                from += 1;
                if self.is_word(from, "on") && self.is_punct(from + 1, b'(') {
                    let close = self.close_of(from + 1)?;
                    self.expression(Slice::new(from + 2, close), scope)?;
                    from = close + 1;
                }
                continue;
            }
            if self.is_any_word(from, &SELECT_MODIFIERS) {
                from += 1;
                continue;
            }
            break;
        }
        let mut columns = Some(Vec::new());
        for item in self.split_commas(Slice::new(from, slice.to))? {
            let Item {
                expression,
                output,
                certain,
                aliased,
            } = self.item(item);
            self.expression(expression, scope)?;
            match (&output, certain, columns.as_mut()) {
                (Some(name), true, Some(list)) => list.push(name.clone()),
                _ => columns = None,
            }
            if let Some(name) = output.filter(|_| aliased) {
                self.facts.scopes[scope].outputs.push(name);
            }
        }
        Ok(columns)
    }

    /// What one select-list item outputs: `expr AS name`, a bare or qualified column, or `expr name`.
    fn item(&self, item: Slice) -> Item {
        let whole = Item {
            expression: item,
            output: None,
            certain: false,
            aliased: false,
        };
        if item.len() == 0 {
            return whole;
        }
        let Some(last) = item.to.checked_sub(1).and_then(|index| self.token(index)) else {
            return whole;
        };
        if !last.is_name() {
            return whole;
        }
        let name = Some(last.value.clone());
        if item.len() >= 3 && self.is_word(item.to - 2, "as") {
            return Item {
                expression: Slice::new(item.from, item.to - 2),
                output: name,
                certain: true,
                aliased: true,
            };
        }
        if self.is_column_reference(item) {
            return Item {
                expression: item,
                output: name,
                certain: true,
                aliased: false,
            };
        }
        let before = (item.len() >= 2).then(|| self.token(item.to - 2)).flatten();
        let implicit_alias = before.is_some_and(|token| match token.kind {
            Kind::Punct(byte) => byte == b')' || byte == b']',
            _ => true,
        });
        if implicit_alias {
            return Item {
                expression: Slice::new(item.from, item.to - 1),
                output: name,
                certain: false,
                aliased: true,
            };
        }
        whole
    }

    /// `name`, `q.name` or `s.q.name`: names joined by dots.
    fn is_column_reference(&self, item: Slice) -> bool {
        if item.len().is_multiple_of(2) || item.len() > 5 {
            return false;
        }
        (item.from..item.to).all(|index| {
            if (index - item.from).is_multiple_of(2) {
                self.is_name(index)
            } else {
                self.is_punct(index, b'.')
            }
        })
    }
}
