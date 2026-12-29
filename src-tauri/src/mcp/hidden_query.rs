//! How `run_query`, `explain_query` and `execute_statement` keep to what a connection hides
//! (`hidden.rs`). Two checks, both a convenience and neither a guarantee:
//!
//! 1. Before the statement runs, its text: no hidden table, no hidden column next to its table, no function
//!    that reads a table named in a string, no planner statistics. A write may not name a table with hidden
//!    columns at all, since it could copy them into a visible one.
//! 2. After a read, its result: a column the driver traces to a hidden table refuses the whole result, one
//!    traced to a hidden column is dropped, and a column it cannot trace (a computed value) refuses the
//!    result when the statement names a table with hidden columns, as it may be computed from one.
//!
//! A view, a function or a catalog read can still reach hidden data: only a separate MCP user without grants
//! on it closes those paths.

use crate::domain::EngineKind;
use crate::sql::named_words;

use super::hidden::{HiddenObjects, same};
use super::read_query::ReadOutput;

/// What the statement is for: a write is held to more than a read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatementUse {
    Read,
    Write,
}

/// Names that reach a table without naming it as a word: PostgreSQL functions that run a query or read a
/// table given in a string, and the planner statistics, which hold sample values of every column. Refused
/// only while the connection hides something.
const BYPASSES: [&str; 22] = [
    "query_to_xml",
    "query_to_xmlschema",
    "query_to_xml_and_xmlschema",
    "table_to_xml",
    "table_to_xmlschema",
    "table_to_xml_and_xmlschema",
    "cursor_to_xml",
    "cursor_to_xmlschema",
    "schema_to_xml",
    "schema_to_xmlschema",
    "schema_to_xml_and_xmlschema",
    "database_to_xml",
    "database_to_xmlschema",
    "database_to_xml_and_xmlschema",
    "ts_stat",
    "pg_stats",
    "pg_stats_ext",
    "pg_stats_ext_exprs",
    "pg_statistic",
    "pg_statistic_ext_data",
    // MySQL: histograms hold sample values.
    "column_statistics",
    "innodb_column_statistics",
];

/// Refuses `sql` when its text reaches what `hidden` hides. The message says why, for the agent.
pub fn check_statement(
    hidden: &HiddenObjects,
    engine: EngineKind,
    sql: &str,
    statement_use: StatementUse,
) -> Result<(), String> {
    if hidden.is_empty() {
        return Ok(());
    }
    let words = named_words(engine, sql);
    if let Some(table) = hidden.hidden_table_named(&words) {
        return Err(format!(
            "`{}` is hidden from agents on this connection",
            table.table
        ));
    }
    if let Some(column) = hidden.hidden_column_named(&words, None) {
        return Err(format!(
            "column `{}` of `{}` is hidden from agents on this connection",
            column.column, column.table
        ));
    }
    if let Some(word) = words
        .iter()
        .find(|word| BYPASSES.iter().any(|bypass| same(word, bypass)))
    {
        return Err(format!(
            "`{word}` can read hidden tables or columns, so it is refused while this connection hides some"
        ));
    }
    if statement_use == StatementUse::Write
        && let Some(table) = hidden.table_with_hidden_columns_named(&words)
    {
        return Err(format!(
            "`{table}` has columns hidden from agents, and a write could copy them into a visible one, so \
             writes may not name it"
        ));
    }
    Ok(())
}

/// `output` without the columns `hidden` hides, or why the whole result is refused. `sql` is the statement
/// that produced it.
pub fn filter_result(
    hidden: &HiddenObjects,
    engine: EngineKind,
    sql: &str,
    output: ReadOutput,
) -> Result<ReadOutput, String> {
    if hidden.is_empty() || output.columns.is_empty() {
        return Ok(output);
    }
    let words = named_words(engine, sql);
    let traced_only = hidden.table_with_hidden_columns_named(&words);
    let mut keep = Vec::with_capacity(output.columns.len());
    for column in &output.columns {
        let Some(source) = &column.source else {
            if let Some(table) = traced_only {
                return Err(format!(
                    "column `{}` is computed, and Oxbow cannot tell whether it reads the hidden columns of \
                     `{table}`. Select plain columns of `{table}`, without expressions, functions or \
                     aggregates",
                    column.name
                ));
            }
            keep.push(true);
            continue;
        };
        if hidden.hides_table(&source.schema, &source.table) {
            return Err(format!(
                "the result reads `{}`, which is hidden from agents on this connection",
                source.table
            ));
        }
        keep.push(!hidden.hides_column(&source.schema, &source.table, &source.column));
    }
    if keep.iter().all(|kept| *kept) {
        return Ok(output);
    }
    if !keep.iter().any(|kept| *kept) {
        return Err("every column of the result is hidden from agents on this connection".into());
    }
    Ok(ReadOutput {
        columns: kept(output.columns, &keep),
        rows: output
            .rows
            .into_iter()
            .map(|row| kept(row, &keep))
            .collect(),
        truncated: output.truncated,
    })
}

/// The values of `values` whose position is `true` in `keep`.
fn kept<T>(values: Vec<T>, keep: &[bool]) -> Vec<T> {
    values
        .into_iter()
        .zip(keep)
        .filter_map(|(value, kept)| kept.then_some(value))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Cell, ColumnMeta, ColumnSource};
    use crate::mcp::hidden::{HiddenColumn, HiddenTable};

    const PG: EngineKind = EngineKind::Postgres;
    const MY: EngineKind = EngineKind::MySql;

    fn hidden() -> HiddenObjects {
        HiddenObjects {
            tables: vec![HiddenTable {
                schema: "public".into(),
                table: "secrets".into(),
            }],
            columns: vec![HiddenColumn {
                schema: "public".into(),
                table: "people".into(),
                column: "ssn".into(),
            }],
        }
    }

    fn read(sql: &str) -> Result<(), String> {
        check_statement(&hidden(), PG, sql, StatementUse::Read)
    }

    fn write(sql: &str) -> Result<(), String> {
        check_statement(&hidden(), PG, sql, StatementUse::Write)
    }

    fn column(name: &str, source: Option<(&str, &str)>) -> ColumnMeta {
        ColumnMeta {
            name: name.into(),
            type_name: "text".into(),
            nullable: None,
            is_primary_key: false,
            source: source.map(|(table, column)| ColumnSource {
                schema: "public".into(),
                table: table.into(),
                column: column.into(),
            }),
        }
    }

    fn output(columns: Vec<ColumnMeta>) -> ReadOutput {
        let row: Vec<Cell> = (0..columns.len())
            .map(|index| Cell::Text(format!("v{index}")))
            .collect();
        ReadOutput {
            columns,
            rows: vec![row],
            truncated: false,
        }
    }

    fn filter(sql: &str, columns: Vec<ColumnMeta>) -> Result<ReadOutput, String> {
        filter_result(&hidden(), PG, sql, output(columns))
    }

    #[test]
    fn a_statement_naming_a_hidden_table_is_refused_quoted_or_qualified() {
        for sql in [
            "SELECT * FROM secrets",
            "SELECT * FROM public.\"Secrets\"",
            "SELECT id FROM people WHERE id IN (SELECT id FROM SECRETS)",
        ] {
            assert!(
                read(sql).unwrap_err().contains("`secrets` is hidden"),
                "{sql}"
            );
        }
        assert!(
            check_statement(&hidden(), MY, "SELECT * FROM `secrets`", StatementUse::Read).is_err()
        );
    }

    #[test]
    fn a_hidden_column_is_refused_only_next_to_its_table() {
        assert!(
            read("SELECT ssn FROM people")
                .unwrap_err()
                .contains("`ssn`")
        );
        assert!(read("SELECT id FROM people p WHERE p.ssn LIKE '1%'").is_err());
        // Another table's `ssn` is not hidden.
        assert_eq!(read("SELECT ssn FROM applicants"), Ok(()));
        // A string or a comment names nothing.
        assert_eq!(read("SELECT 'secrets' AS word -- secrets"), Ok(()));
        assert_eq!(read("SELECT * FROM people"), Ok(()));
    }

    #[test]
    fn functions_that_read_a_table_named_in_a_string_are_refused() {
        assert!(read("SELECT query_to_xml('select * from secrets', true, false, '')").is_err());
        assert!(read("SELECT * FROM pg_stats WHERE tablename = 'people'").is_err());
        assert!(
            check_statement(
                &hidden(),
                MY,
                "SELECT * FROM information_schema.column_statistics",
                StatementUse::Read
            )
            .is_err()
        );
    }

    #[test]
    fn a_write_may_not_name_a_table_with_hidden_columns() {
        assert!(
            write("UPDATE people SET name = 'x' WHERE id = 1")
                .unwrap_err()
                .contains("`people` has columns hidden")
        );
        assert!(write("INSERT INTO notes SELECT * FROM people").is_err());
        assert!(write("DELETE FROM secrets").is_err());
        assert_eq!(write("UPDATE notes SET body = 'x' WHERE id = 1"), Ok(()));
    }

    #[test]
    fn nothing_hidden_checks_nothing() {
        let none = HiddenObjects::default();
        assert_eq!(
            check_statement(&none, PG, "SELECT * FROM pg_stats", StatementUse::Write),
            Ok(())
        );
        let unchanged = filter_result(&none, PG, "SELECT 1", output(vec![column("one", None)]));
        assert_eq!(unchanged.unwrap().columns.len(), 1);
    }

    #[test]
    fn a_hidden_column_is_dropped_from_the_result_with_its_values() {
        let result = filter(
            "SELECT * FROM people",
            vec![
                column("id", Some(("people", "id"))),
                column("ssn", Some(("people", "ssn"))),
                column("name", Some(("people", "name"))),
            ],
        )
        .unwrap();
        let names: Vec<&str> = result.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["id", "name"]);
        assert_eq!(
            result.rows,
            [vec![Cell::Text("v0".into()), Cell::Text("v2".into())]]
        );
    }

    #[test]
    fn an_alias_does_not_hide_where_a_column_comes_from() {
        let result = filter(
            "SELECT * FROM (SELECT id, ssn AS x FROM people) p",
            vec![
                column("id", Some(("people", "id"))),
                column("x", Some(("people", "ssn"))),
            ],
        )
        .unwrap();
        assert_eq!(result.columns.len(), 1);
    }

    #[test]
    fn a_result_traced_to_a_hidden_table_is_refused() {
        let refused = filter(
            "SELECT * FROM v",
            vec![column("value", Some(("secrets", "value")))],
        );
        assert!(refused.unwrap_err().contains("`secrets`"));
    }

    #[test]
    fn a_computed_column_refuses_the_result_when_a_table_with_hidden_columns_is_named() {
        let refused = filter(
            "SELECT id, md5(p::text) FROM people p",
            vec![column("id", Some(("people", "id"))), column("md5", None)],
        );
        assert!(refused.unwrap_err().contains("computed"));
        // Without such a table, computed values pass.
        let kept = filter("SELECT count(*) FROM orders", vec![column("count", None)]).unwrap();
        assert_eq!(kept.columns.len(), 1);
    }

    #[test]
    fn a_result_of_only_hidden_columns_is_refused() {
        let refused = filter(
            "SELECT * FROM people",
            vec![column("ssn", Some(("people", "ssn")))],
        );
        assert!(refused.unwrap_err().contains("every column"));
    }
}
