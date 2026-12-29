//! Query parameters written in the editor: `:name` on every engine, and `?` where the engine itself uses it
//! (MySQL, MariaDB and SQLite; in PostgreSQL `?` is a JSON operator). They are found with the splitter's
//! lexical rules, so nothing inside a string, a quoted identifier or a comment is a parameter, and neither
//! is a PostgreSQL cast (`::int`), a MySQL assignment (`:=`), a label (`done:`) or an array slice
//! (`a[1:n]`).
//!
//! Binding replaces each mark with the engine's placeholder and returns the values in placeholder order, so
//! they go to the driver as real parameters and never into the SQL text.

use std::collections::HashMap;

use serde::Serialize;

use crate::domain::Cell;

use super::dialect::{Dialect, is_ident_byte};

/// One parameter mark in a statement, as byte offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ParameterMark {
    /// `name` for `:name`; the position (`1`, `2`…) among the statement's `?` marks for a `?`, or the
    /// number written after it for SQLite's `?NNN`.
    pub(super) name: String,
    pub(super) start: usize,
    pub(super) end: usize,
}

/// A statement with its parameters bound: the SQL to send and the values of its placeholders, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct BoundStatement {
    pub sql: String,
    pub params: Vec<Cell>,
}

/// A parameter the statement uses that was given no value; nothing was sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("no value for the parameter {name}")]
pub struct MissingParameter {
    pub name: String,
}

/// The parameter marks of `statement`, in order.
pub(super) fn marks<D: Dialect>(dialect: &D, statement: &str) -> Vec<ParameterMark> {
    let bytes = statement.as_bytes();
    let mut marks = Vec::new();
    let mut positional = 0;
    let mut brackets = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        if let Some(skipped) = dialect.skip_opaque(bytes, i) {
            i = skipped.end();
            continue;
        }
        let byte = bytes[i];
        if is_ident_byte(byte) {
            while i < bytes.len() && is_ident_byte(bytes[i]) {
                i += 1;
            }
            continue;
        }
        match byte {
            b'[' => brackets += 1,
            b']' => brackets = brackets.saturating_sub(1),
            b':' if brackets == 0 => {
                if let Some(mark) = named_mark(statement, i) {
                    i = mark.end;
                    marks.push(mark);
                    continue;
                }
            }
            b'?' if dialect.question_mark_parameters() => {
                let mark = question_mark(statement, i, &mut positional);
                i = mark.end;
                marks.push(mark);
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    marks
}

/// The `:name` mark whose colon is at `colon`, if it is one: the colon must not follow another colon or a
/// word, and a letter or `_` must follow it.
fn named_mark(statement: &str, colon: usize) -> Option<ParameterMark> {
    let bytes = statement.as_bytes();
    let before = colon.checked_sub(1).map(|at| bytes[at]);
    if before.is_some_and(|byte| byte == b':' || is_ident_byte(byte)) {
        return None;
    }
    let first = *bytes.get(colon + 1)?;
    if !(first.is_ascii_alphabetic() || first == b'_' || first >= 0x80) {
        return None;
    }
    let mut end = colon + 1;
    while end < bytes.len() && is_ident_byte(bytes[end]) {
        end += 1;
    }
    // Every special byte is ASCII, so `colon + 1..end` falls on char boundaries.
    let name = statement.get(colon + 1..end)?.to_owned();
    Some(ParameterMark {
        name,
        start: colon,
        end,
    })
}

/// The `?` mark at `at`: `?NNN` names its number, a bare `?` takes the next position.
fn question_mark(statement: &str, at: usize, positional: &mut usize) -> ParameterMark {
    let bytes = statement.as_bytes();
    let mut end = at + 1;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    let name = match statement.get(at + 1..end) {
        Some(digits) if !digits.is_empty() => digits
            .parse::<u64>()
            .map_or_else(|_| digits.to_owned(), |number| number.to_string()),
        _ => {
            *positional += 1;
            positional.to_string()
        }
    };
    ParameterMark {
        name,
        start: at,
        end,
    }
}

/// The names of the parameters of `statement`, each once, in the order they first appear.
pub(super) fn names<D: Dialect>(dialect: &D, statement: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for mark in marks(dialect, statement) {
        if !names.contains(&mark.name) {
            names.push(mark.name);
        }
    }
    names
}

/// `statement` with each parameter mark replaced by `placeholder(n)` (counting from 1) and the value of
/// each placeholder, in order. A name used twice gets two placeholders, since MySQL's `?` cannot be reused.
pub(super) fn bind<D: Dialect>(
    dialect: &D,
    statement: &str,
    values: &HashMap<String, Cell>,
    placeholder: impl Fn(usize) -> String,
) -> Result<BoundStatement, MissingParameter> {
    let mut sql = String::with_capacity(statement.len());
    let mut params = Vec::new();
    let mut copied = 0;
    for mark in marks(dialect, statement) {
        let Some(value) = values.get(&mark.name) else {
            return Err(MissingParameter { name: mark.name });
        };
        sql.push_str(&statement[copied..mark.start]);
        params.push(value.clone());
        sql.push_str(&placeholder(params.len()));
        copied = mark.end;
    }
    sql.push_str(&statement[copied..]);
    Ok(BoundStatement { sql, params })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use crate::domain::{Cell, EngineKind};
    use crate::sql::{ReadOnlyRefusal, bind_parameters, check_read_only, parameter_names};

    const PG: EngineKind = EngineKind::Postgres;
    const MY: EngineKind = EngineKind::MySql;
    const LITE: EngineKind = EngineKind::Sqlite;

    fn values(pairs: &[(&str, Cell)]) -> HashMap<String, Cell> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect()
    }

    #[test]
    fn named_parameters_are_found_once_in_order() {
        let sql = "SELECT * FROM t WHERE a = :first AND b = :second OR a = :first";

        for engine in [PG, MY, LITE] {
            assert_eq!(
                parameter_names(engine, sql),
                ["first", "second"],
                "{engine:?}"
            );
        }
    }

    #[test]
    fn casts_assignments_labels_and_slices_are_not_parameters() {
        assert!(parameter_names(PG, "SELECT a::int, b::text FROM t").is_empty());
        assert!(parameter_names(PG, "SELECT arr[1:2], arr[lo:hi] FROM t").is_empty());
        assert!(parameter_names(MY, "SELECT @n := 1").is_empty());
        assert!(parameter_names(MY, "done:LOOP SELECT 1; END LOOP").is_empty());
        assert!(parameter_names(PG, "SELECT 10:30").is_empty());
    }

    #[test]
    fn strings_quoted_names_and_comments_hide_parameters() {
        let sql = "SELECT ':a', \"b:c\", $$ :d $$ -- :e\n /* :f */ FROM t WHERE x = :real";

        assert_eq!(parameter_names(PG, sql), ["real"]);
        assert_eq!(
            parameter_names(MY, "SELECT ':a', `:b` # :c\n FROM t WHERE x = :real"),
            ["real"]
        );
        assert_eq!(
            parameter_names(LITE, "SELECT [:a], ':b' FROM t WHERE x = :real"),
            ["real"]
        );
    }

    #[test]
    fn question_marks_are_parameters_only_where_the_engine_uses_them() {
        let sql = "SELECT * FROM t WHERE a = ? AND b = ?";

        assert_eq!(parameter_names(MY, sql), ["1", "2"]);
        assert_eq!(parameter_names(EngineKind::MariaDb, sql), ["1", "2"]);
        assert_eq!(parameter_names(LITE, sql), ["1", "2"]);
        assert!(parameter_names(PG, "SELECT data ? 'key' FROM t").is_empty());
        assert!(parameter_names(MY, "SELECT '?'").is_empty());
    }

    #[test]
    fn sqlite_numbered_question_marks_name_their_number() {
        assert_eq!(parameter_names(LITE, "SELECT ?1, ?2, ?1"), ["1", "2"]);
    }

    #[test]
    fn postgres_binds_numbered_placeholders() {
        let bound = bind_parameters(
            PG,
            "SELECT ':x', a::int FROM t WHERE a = :id OR b = :id",
            &values(&[("id", Cell::Text("7".into()))]),
        )
        .unwrap();

        assert_eq!(
            bound.sql,
            "SELECT ':x', a::int FROM t WHERE a = $1 OR b = $2"
        );
        assert_eq!(
            bound.params,
            [Cell::Text("7".into()), Cell::Text("7".into())]
        );
    }

    #[test]
    fn mysql_binds_question_marks_in_order() {
        let bound = bind_parameters(
            MY,
            "SELECT * FROM t WHERE a = :a AND b = ? AND c = :a",
            &values(&[("a", Cell::Int(1)), ("1", Cell::Null)]),
        )
        .unwrap();

        assert_eq!(bound.sql, "SELECT * FROM t WHERE a = ? AND b = ? AND c = ?");
        assert_eq!(bound.params, [Cell::Int(1), Cell::Null, Cell::Int(1)]);
    }

    #[test]
    fn sqlite_binds_numbered_placeholders() {
        let bound = bind_parameters(
            LITE,
            "SELECT :name, ?",
            &values(&[("name", Cell::Text("é".into())), ("1", Cell::Int(2))]),
        )
        .unwrap();

        assert_eq!(bound.sql, "SELECT ?1, ?2");
    }

    #[test]
    fn a_value_is_never_written_into_the_sql() {
        let bound = bind_parameters(
            PG,
            "SELECT :v",
            &values(&[("v", Cell::Text("'); DROP TABLE t; --".into()))]),
        )
        .unwrap();

        assert_eq!(bound.sql, "SELECT $1");
    }

    #[test]
    fn a_parameter_without_a_value_is_refused() {
        let error =
            bind_parameters(PG, "SELECT :a, :b", &values(&[("a", Cell::Null)])).unwrap_err();

        assert_eq!(error.name, "b");
    }

    #[test]
    fn a_statement_without_parameters_is_left_alone() {
        let bound = bind_parameters(MY, "SELECT 'x?'", &HashMap::new()).unwrap();

        assert_eq!(bound.sql, "SELECT 'x?'");
        assert!(bound.params.is_empty());
    }

    #[test]
    fn names_after_non_ascii_text_bind_at_the_right_bytes() {
        let bound = bind_parameters(
            PG,
            "SELECT 'ñandú', :país",
            &values(&[("país", Cell::Int(1))]),
        )
        .unwrap();

        assert_eq!(bound.sql, "SELECT 'ñandú', $1");
    }

    #[test]
    fn a_bound_statement_still_goes_through_the_read_only_check() {
        for engine in [PG, MY, LITE] {
            let write = bind_parameters(
                engine,
                "DELETE FROM t WHERE id = :id",
                &values(&[("id", Cell::Int(1))]),
            )
            .unwrap();
            let read = bind_parameters(
                engine,
                "SELECT * FROM t WHERE id = :id",
                &values(&[("id", Cell::Text("DELETE FROM t".into()))]),
            )
            .unwrap();

            assert_eq!(
                check_read_only(engine, &write.sql),
                Err(ReadOnlyRefusal::ChangesData),
                "{engine:?}"
            );
            assert_eq!(check_read_only(engine, &read.sql), Ok(()), "{engine:?}");
        }
    }
}
