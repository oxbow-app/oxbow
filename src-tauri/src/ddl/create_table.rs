//! Edits the text of a SQLite `CREATE TABLE`, the only place that holds everything about a table: no pragma
//! gives `CHECK` expressions or conflict clauses, so regenerating the statement from the catalog would lose
//! them. Only the part that changes is rewritten; everything else stays as the user wrote it. Pure text work.

use super::types::ColumnDef;

/// Why a `CREATE TABLE` could not be edited. The change is refused rather than guessed at.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CreateTableError {
    #[error("the table's definition could not be read")]
    Unreadable,
    #[error("column \"{0}\" is not in the table's definition")]
    NoSuchColumn(String),
    #[error("the foreign key on {0} is not in the table's definition")]
    NoSuchForeignKey(String),
}

/// A word, a quoted name, a string, or one punctuation byte, with its place in the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Token {
    start: usize,
    end: usize,
    /// Whether this is a bare word, the only kind that can be a keyword.
    word: bool,
    /// Parentheses open around it.
    depth: usize,
}

fn lex(sql: &str) -> Result<Vec<Token>, CreateTableError> {
    let bytes = sql.as_bytes();
    let mut tokens = Vec::new();
    let mut depth = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        match bytes[i] {
            byte if byte.is_ascii_whitespace() => {
                i += 1;
                continue;
            }
            b'-' if bytes.get(i + 1) == Some(&b'-') => {
                i = sql[i..].find('\n').map_or(bytes.len(), |at| i + at);
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i = sql[i + 2..]
                    .find("*/")
                    .map(|at| i + 2 + at + 2)
                    .ok_or(CreateTableError::Unreadable)?;
                continue;
            }
            quote @ (b'\'' | b'"' | b'`') => {
                i += 1;
                loop {
                    match bytes.get(i) {
                        None => return Err(CreateTableError::Unreadable),
                        Some(&byte) if byte == quote && bytes.get(i + 1) == Some(&quote) => i += 2,
                        Some(&byte) if byte == quote => break,
                        Some(_) => i += 1,
                    }
                }
                i += 1;
            }
            b'[' => {
                i = sql[i..]
                    .find(']')
                    .map(|at| i + at + 1)
                    .ok_or(CreateTableError::Unreadable)?;
            }
            b'(' => {
                tokens.push(Token {
                    start,
                    end: i + 1,
                    word: false,
                    depth,
                });
                depth += 1;
                i += 1;
                continue;
            }
            b')' => {
                depth = depth.checked_sub(1).ok_or(CreateTableError::Unreadable)?;
                i += 1;
            }
            byte if is_word_byte(byte) => {
                while bytes.get(i).is_some_and(|&byte| is_word_byte(byte)) {
                    i += 1;
                }
                tokens.push(Token {
                    start,
                    end: i,
                    word: true,
                    depth,
                });
                continue;
            }
            _ => i += 1,
        }
        tokens.push(Token {
            start,
            end: i,
            word: false,
            depth,
        });
    }
    Ok(tokens)
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

/// A name as written, without its quotes.
fn unquoted(text: &str) -> String {
    let inner = |open: char, close: char| {
        text.strip_prefix(open)
            .and_then(|rest| rest.strip_suffix(close))
    };
    for quote in ['"', '`', '\''] {
        if let Some(name) = inner(quote, quote) {
            return name.replace(&format!("{quote}{quote}"), &quote.to_string());
        }
    }
    inner('[', ']').unwrap_or(text).to_owned()
}

/// A `CREATE TABLE` cut at its definitions: what precedes the `(`, each definition, and what follows the `)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateTable {
    /// Between `)` and the end: `WITHOUT ROWID`, `STRICT`.
    tail: String,
    definitions: Vec<String>,
}

impl CreateTable {
    pub fn parse(sql: &str) -> Result<Self, CreateTableError> {
        let tokens = lex(sql)?;
        let open = tokens
            .iter()
            .find(|token| token.depth == 0 && &sql[token.start..token.end] == "(")
            .ok_or(CreateTableError::Unreadable)?;
        let close = tokens
            .iter()
            .find(|token| {
                token.start > open.start && token.depth == 0 && &sql[token.start..token.end] == ")"
            })
            .ok_or(CreateTableError::Unreadable)?;
        let mut definitions = Vec::new();
        let mut from = open.end;
        for token in &tokens {
            if token.start > open.start
                && token.start < close.start
                && token.depth == 1
                && &sql[token.start..token.end] == ","
            {
                definitions.push(sql[from..token.start].trim().to_owned());
                from = token.end;
            }
        }
        definitions.push(sql[from..close.start].trim().to_owned());
        Ok(Self {
            tail: sql[close.end..].trim().to_owned(),
            definitions,
        })
    }

    /// The statement that creates this table as `quoted_name`.
    pub fn to_sql(&self, quoted_name: &str) -> String {
        let mut sql = format!(
            "CREATE TABLE {quoted_name} (\n  {}\n)",
            self.definitions.join(",\n  ")
        );
        if !self.tail.is_empty() {
            sql.push(' ');
            sql.push_str(&self.tail);
        }
        sql
    }

    /// Gives column `after.name` the type, nullability, default and collation of `after`. Its other
    /// constraints (primary key, `CHECK`, `REFERENCES`, generated expression) stay.
    pub fn alter_column(&mut self, after: &ColumnDef) -> Result<(), CreateTableError> {
        let definition = self
            .definitions
            .iter_mut()
            .find(|definition| column_name(definition).is_some_and(|name| same(&name, &after.name)))
            .ok_or_else(|| CreateTableError::NoSuchColumn(after.name.clone()))?;
        *definition = rewrite_column(definition, after)?;
        Ok(())
    }

    /// Removes column `name`, with the table constraints that name it: a primary key or unique constraint over
    /// it goes with it, as when PostgreSQL drops a column. A constraint on the other side of a foreign key keeps.
    pub fn drop_column(&mut self, name: &str) -> Result<(), CreateTableError> {
        let index = self
            .definitions
            .iter()
            .position(|definition| column_name(definition).is_some_and(|found| same(&found, name)))
            .ok_or_else(|| CreateTableError::NoSuchColumn(name.to_owned()))?;
        self.definitions.remove(index);
        self.definitions
            .retain(|definition| !constraint_mentions(definition, name));
        Ok(())
    }

    /// The name the statement gives the foreign key on `columns`, if any.
    pub fn foreign_key_name(&self, columns: &[String]) -> Option<String> {
        self.named_foreign_keys()
            .into_iter()
            .find(|(_, found)| same_columns(found, columns))
            .map(|(name, _)| name)
    }

    /// The columns of the foreign key the statement names `name`.
    pub fn foreign_key_columns(&self, name: &str) -> Option<Vec<String>> {
        self.named_foreign_keys()
            .into_iter()
            .find(|(found, _)| same(found, name))
            .map(|(_, columns)| columns)
    }

    fn named_foreign_keys(&self) -> Vec<(String, Vec<String>)> {
        let mut keys = Vec::new();
        for definition in &self.definitions {
            if let Some(columns) = foreign_key_columns(definition) {
                if let Some(name) = constraint_name(definition) {
                    keys.push((name, columns));
                }
                continue;
            }
            let (Some(column), Ok(tokens)) = (column_name(definition), lex(definition)) else {
                continue;
            };
            let reference = constraints_of(definition, &tokens)
                .into_iter()
                .find(|part| part.kind == Constraint::References);
            if let Some(name) =
                reference.and_then(|part| constraint_name(&definition[part.start..part.end]))
            {
                keys.push((name, vec![column]));
            }
        }
        keys
    }

    /// Every `CHECK`, on the table or on a column, in order: its name, if it has one, and its condition.
    pub fn checks(&self) -> Vec<(Option<String>, String)> {
        let mut checks = Vec::new();
        for definition in &self.definitions {
            if column_name(definition).is_none() {
                checks.extend(check_of(definition));
                continue;
            }
            let Ok(tokens) = lex(definition) else {
                continue;
            };
            checks.extend(
                constraints_of(definition, &tokens)
                    .into_iter()
                    .filter_map(|part| check_of(&definition[part.start..part.end])),
            );
        }
        checks
    }

    /// Adds a table constraint. It goes last: SQLite wants the columns before the constraints.
    pub fn add_constraint(&mut self, constraint: String) {
        self.definitions.push(constraint);
    }

    /// Removes the foreign key on `columns`, declared on the table or on the column.
    pub fn drop_foreign_key(&mut self, columns: &[String]) -> Result<(), CreateTableError> {
        let table_level = self.definitions.iter().position(|definition| {
            foreign_key_columns(definition).is_some_and(|found| same_columns(&found, columns))
        });
        if let Some(index) = table_level {
            self.definitions.remove(index);
            return Ok(());
        }
        let missing = || CreateTableError::NoSuchForeignKey(columns.join(", "));
        let [column] = columns else {
            return Err(missing());
        };
        let definition = self
            .definitions
            .iter_mut()
            .find(|definition| column_name(definition).is_some_and(|name| same(&name, column)))
            .ok_or_else(missing)?;
        let tokens = lex(definition).map_err(|_| missing())?;
        let parts = constraints_of(definition, &tokens);
        let reference = parts
            .iter()
            .find(|part| part.kind == Constraint::References)
            .ok_or_else(missing)?;
        let (start, end) = (reference.start, reference.end);
        *definition = format!("{} {}", definition[..start].trim_end(), &definition[end..])
            .trim_end()
            .to_owned();
        Ok(())
    }
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn same_columns(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
}

/// The `x` of a text that starts `CONSTRAINT x`.
fn constraint_name(text: &str) -> Option<String> {
    let tokens = lex(text).ok()?;
    let (first, name) = (tokens.first()?, tokens.get(1)?);
    is_keyword(text, first, "constraint").then(|| unquoted(&text[name.start..name.end]))
}

/// The name and condition of a text that is a `[CONSTRAINT x] CHECK (...)`.
fn check_of(text: &str) -> Option<(Option<String>, String)> {
    let tokens = lex(text).ok()?;
    let name = constraint_name(text);
    let at = if name.is_some() { 2 } else { 0 };
    if !is_keyword(text, tokens.get(at)?, "check") {
        return None;
    }
    let open = tokens.get(at + 1)?;
    let close = tokens[at + 2..]
        .iter()
        .find(|token| token.depth == open.depth && &text[token.start..token.end] == ")")?;
    Some((name, text[open.end..close.start].trim().to_owned()))
}

/// Whether a table constraint is over `column`. A foreign key counts only by its own columns, and the
/// constraint's name and strings are not references.
fn constraint_mentions(definition: &str, column: &str) -> bool {
    if column_name(definition).is_some() {
        return false;
    }
    if let Some(columns) = foreign_key_columns(definition) {
        return columns.iter().any(|found| same(found, column));
    }
    let Ok(tokens) = lex(definition) else {
        return false;
    };
    let skip = if constraint_name(definition).is_some() {
        2
    } else {
        0
    };
    tokens[skip..].iter().any(|token| {
        let text = &definition[token.start..token.end];
        !text.starts_with('\'') && same(&unquoted(text), column)
    })
}

fn is_keyword(sql: &str, token: &Token, keyword: &str) -> bool {
    token.word && sql[token.start..token.end].eq_ignore_ascii_case(keyword)
}

/// The name a definition declares, or `None` for a table constraint. A quoted `"check"` is a column.
fn column_name(definition: &str) -> Option<String> {
    let tokens = lex(definition).ok()?;
    let first = tokens.first()?;
    let is_constraint = ["constraint", "primary", "unique", "check", "foreign"]
        .iter()
        .any(|keyword| is_keyword(definition, first, keyword));
    (!is_constraint).then(|| unquoted(&definition[first.start..first.end]))
}

/// The columns of a table-level `FOREIGN KEY (...)`.
fn foreign_key_columns(definition: &str) -> Option<Vec<String>> {
    let tokens = lex(definition).ok()?;
    let foreign = tokens
        .iter()
        .position(|token| token.depth == 0 && is_keyword(definition, token, "foreign"))?;
    if column_name(definition).is_some() {
        return None;
    }
    let open = tokens[foreign..]
        .iter()
        .position(|token| &definition[token.start..token.end] == "(")?
        + foreign;
    Some(
        tokens[open + 1..]
            .iter()
            .take_while(|token| token.depth == 1)
            .filter(|token| !matches!(&definition[token.start..token.end], "," | ")"))
            .map(|token| unquoted(&definition[token.start..token.end]))
            .collect(),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Constraint {
    NotNull,
    Null,
    Default,
    Collate,
    References,
    Other,
}

/// One column constraint, with a `CONSTRAINT name` before it included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Part {
    kind: Constraint,
    start: usize,
    end: usize,
}

/// Where each constraint of a column definition starts. `NULL` and `DEFAULT` inside `ON DELETE SET NULL` or
/// `DEFAULT NULL`, `NOT` in `NOT DEFERRABLE` and `AS` in `GENERATED ALWAYS AS` belong to the constraint before.
fn constraints_of(definition: &str, tokens: &[Token]) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    let mut named_at = None;
    for (index, token) in tokens.iter().enumerate().skip(1) {
        if token.depth != 0 || !token.word {
            continue;
        }
        let is = |keyword: &str| is_keyword(definition, token, keyword);
        let after = |keyword: &str| is_keyword(definition, &tokens[index - 1], keyword);
        let before = |keyword: &str| {
            tokens
                .get(index + 1)
                .is_some_and(|next| is_keyword(definition, next, keyword))
        };
        if is("constraint") {
            named_at = Some(token.start);
            continue;
        }
        let kind = if is("not") && !before("deferrable") {
            Constraint::NotNull
        } else if is("null") && !after("set") && !after("default") && !after("not") {
            Constraint::Null
        } else if is("default") && !after("set") {
            Constraint::Default
        } else if is("collate") {
            Constraint::Collate
        } else if is("references") {
            Constraint::References
        } else if is("primary")
            || is("unique")
            || is("check")
            || is("generated")
            || (is("as") && !after("always"))
        {
            Constraint::Other
        } else {
            continue;
        };
        let start = named_at.take().unwrap_or(token.start);
        if let Some(previous) = parts.last_mut() {
            previous.end = start;
        }
        parts.push(Part {
            kind,
            start,
            end: definition.len(),
        });
    }
    parts
}

fn rewrite_column(definition: &str, after: &ColumnDef) -> Result<String, CreateTableError> {
    let tokens = lex(definition)?;
    let name = tokens.first().ok_or(CreateTableError::Unreadable)?;
    let parts = constraints_of(definition, &tokens);
    let mut sql = format!(
        "{} {}",
        &definition[name.start..name.end],
        after.data_type.trim()
    );
    for part in &parts {
        if part.kind == Constraint::Other || part.kind == Constraint::References {
            sql.push(' ');
            sql.push_str(definition[part.start..part.end].trim());
        }
    }
    if let Some(collation) = after.collation.as_deref().filter(|name| !name.is_empty()) {
        sql.push_str(&format!(" COLLATE \"{}\"", collation.replace('"', "\"\"")));
    }
    if !after.nullable {
        sql.push_str(" NOT NULL");
    }
    if let Some(default) = &after.default {
        sql.push_str(" DEFAULT ");
        sql.push_str(default.trim());
    }
    Ok(sql)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str, data_type: &str, nullable: bool, default: Option<&str>) -> ColumnDef {
        ColumnDef {
            name: name.into(),
            data_type: data_type.into(),
            nullable,
            default: default.map(str::to_owned),
            auto_increment: false,
            on_update: None,
            comment: None,
            collation: None,
        }
    }

    #[test]
    fn altering_a_column_keeps_its_other_constraints_and_the_rest_of_the_table() {
        let mut table = CreateTable::parse(
            "CREATE TABLE t (a VARCHAR(10) NOT NULL DEFAULT 'x,y' CHECK (a <> ','), \"b c\" INT, \
             CHECK (b > 0)) STRICT",
        )
        .unwrap();

        table
            .alter_column(&column("a", "TEXT", true, Some("'z'")))
            .unwrap();

        assert_eq!(
            table.to_sql("\"n\""),
            "CREATE TABLE \"n\" (\n  a TEXT CHECK (a <> ',') DEFAULT 'z',\n  \"b c\" INT,\n  CHECK (b > 0)\n) STRICT"
        );
    }

    #[test]
    fn keywords_inside_another_constraint_do_not_end_it() {
        let mut table = CreateTable::parse(
            "CREATE TABLE t (a INT DEFAULT NULL REFERENCES p (id) ON DELETE SET NULL NOT DEFERRABLE, \
             g INT GENERATED ALWAYS AS (a + 1) STORED)",
        )
        .unwrap();

        table
            .alter_column(&column("a", "BIGINT", false, None))
            .unwrap();
        table
            .alter_column(&column("g", "INTEGER", true, None))
            .unwrap();

        let sql = table.to_sql("n");
        assert!(
            sql.contains("a BIGINT REFERENCES p (id) ON DELETE SET NULL NOT DEFERRABLE NOT NULL"),
            "{sql}"
        );
        assert!(
            sql.contains("g INTEGER GENERATED ALWAYS AS (a + 1) STORED"),
            "{sql}"
        );
    }

    #[test]
    fn a_comment_with_a_comma_or_a_parenthesis_does_not_split_a_definition() {
        let table =
            CreateTable::parse("CREATE TABLE t (\n a INT, -- one, (two\n b INT\n)").unwrap();

        assert_eq!(table.definitions.len(), 2);
    }

    #[test]
    fn dropping_a_column_takes_the_constraints_over_it_and_no_others() {
        let mut table = CreateTable::parse(
            "CREATE TABLE t (a INT, b INT, c INT, CONSTRAINT a_named PRIMARY KEY (a, b), \
             UNIQUE (c), CHECK (b > 0 AND c <> 'a'), FOREIGN KEY (c) REFERENCES q (a))",
        )
        .unwrap();

        table.drop_column("a").unwrap();

        assert_eq!(
            table.to_sql("n"),
            "CREATE TABLE n (\n  b INT,\n  c INT,\n  UNIQUE (c),\n  CHECK (b > 0 AND c <> 'a'),\n  FOREIGN KEY (c) REFERENCES q (a)\n)"
        );
    }

    #[test]
    fn named_foreign_keys_and_checks_are_read_from_the_statement() {
        let table = CreateTable::parse(
            "CREATE TABLE t (a INT CONSTRAINT a_p REFERENCES p, b INT CHECK (b > (0)), c INT, \
             CONSTRAINT k FOREIGN KEY (c) REFERENCES q, CONSTRAINT positive CHECK (c > 0))",
        )
        .unwrap();

        assert_eq!(
            table.foreign_key_name(&["a".to_owned()]).as_deref(),
            Some("a_p")
        );
        assert_eq!(table.foreign_key_columns("k"), Some(vec!["c".to_owned()]));
        assert_eq!(
            table.checks(),
            vec![
                (None, "b > (0)".to_owned()),
                (Some("positive".to_owned()), "c > 0".to_owned()),
            ]
        );
    }

    #[test]
    fn a_missing_column_is_refused() {
        let mut table = CreateTable::parse("CREATE TABLE t (a INT)").unwrap();

        assert_eq!(
            table.alter_column(&column("zz", "TEXT", true, None)),
            Err(CreateTableError::NoSuchColumn("zz".into()))
        );
    }

    #[test]
    fn a_foreign_key_drops_from_the_table_or_from_its_column() {
        let mut table = CreateTable::parse(
            "CREATE TABLE t (a INT REFERENCES p (id) ON DELETE CASCADE, b INT, c INT, \
             CONSTRAINT k FOREIGN KEY (b, \"c\") REFERENCES q (x, y))",
        )
        .unwrap();

        table.drop_foreign_key(&["a".to_owned()]).unwrap();
        table
            .drop_foreign_key(&["B".to_owned(), "c".to_owned()])
            .unwrap();

        assert_eq!(
            table.to_sql("n"),
            "CREATE TABLE n (\n  a INT,\n  b INT,\n  c INT\n)"
        );
        assert_eq!(
            table.drop_foreign_key(&["a".to_owned()]),
            Err(CreateTableError::NoSuchForeignKey("a".into()))
        );
    }
}
