//! Tool results as compact text for the model: every character lands in its context, so rows go out
//! tab-separated, long values are cut and the whole answer has a size budget.

use std::fmt::Write as _;

use crate::domain::{Cell, SchemaTree, TableKind};
use crate::export::cell_text;

use super::read_query::ReadOutput;

/// Longest value, in characters, before it is cut with `…`.
const MAX_CELL_CHARS: usize = 500;
/// Rough budget of one answer, in bytes. Claude Code warns from 10,000 output tokens.
const MAX_TEXT_BYTES: usize = 40_000;

/// The header, the rows and a closing line that says how many rows there are and whether more exist.
pub fn format_rows(output: &ReadOutput, limit: usize) -> String {
    if output.columns.is_empty() {
        return "The statement returned no result set.".to_owned();
    }
    let mut text = String::new();
    let header: Vec<String> = output
        .columns
        .iter()
        .map(|column| format!("{} ({})", escape(&column.name), column.type_name))
        .collect();
    text.push_str(&header.join("\t"));
    text.push('\n');

    let mut shown = 0;
    for row in &output.rows {
        let line: Vec<String> = row.iter().map(value).collect();
        let line = line.join("\t");
        if text.len() + line.len() > MAX_TEXT_BYTES {
            break;
        }
        text.push_str(&line);
        text.push('\n');
        shown += 1;
    }

    let cut_by_size = shown < output.rows.len();
    let _ = match (output.truncated, cut_by_size) {
        (false, false) if shown == 1 => write!(text, "(1 row)"),
        (false, false) => write!(text, "({shown} rows)"),
        (true, false) => write!(
            text,
            "({shown} rows shown; more exist past the limit of {limit}: narrow the query or raise `limit`)"
        ),
        (_, true) => write!(
            text,
            "({shown} rows shown; the answer reached its size budget: select fewer columns or rows)"
        ),
    };
    text
}

/// One line per schema: its name, then its tables and views (views and materialized views marked).
pub fn format_tables(tree: &SchemaTree) -> String {
    if tree.schemas.is_empty() {
        return "No schemas found.".to_owned();
    }
    let mut text = String::new();
    for schema in &tree.schemas {
        let tables: Vec<String> = schema
            .tables
            .iter()
            .map(|table| match table.kind {
                TableKind::Table => table.name.clone(),
                TableKind::View => format!("{} (view)", table.name),
                TableKind::MaterializedView => format!("{} (materialized view)", table.name),
            })
            .collect();
        let _ = writeln!(text, "{}: {}", schema.name, tables.join(", "));
        if text.len() > MAX_TEXT_BYTES {
            text.push_str("(cut: pass `schema` to list one schema)");
            break;
        }
    }
    text
}

/// The JSON plan an `EXPLAIN` returned, as compact JSON. Cut at the size budget, which says so.
pub fn format_plan(output: &ReadOutput) -> String {
    let Some(text) = output
        .rows
        .first()
        .and_then(|row| row.first())
        .and_then(cell_text)
    else {
        return "The statement returned no plan.".to_owned();
    };
    let compact = serde_json::from_str::<serde_json::Value>(&text)
        .and_then(|plan| serde_json::to_string(&plan))
        .unwrap_or_else(|_| text.into_owned());
    if compact.len() <= MAX_TEXT_BYTES {
        return compact;
    }
    let mut end = MAX_TEXT_BYTES;
    while !compact.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n(plan cut at the size limit)", &compact[..end])
}

fn value(cell: &Cell) -> String {
    let Some(text) = cell_text(cell) else {
        return "NULL".to_owned();
    };
    let mut chars = text.char_indices();
    let cut = chars.nth(MAX_CELL_CHARS).map(|(at, _)| at);
    match cut {
        Some(at) => format!("{}…", escape(&text[..at])),
        None => escape(&text),
    }
}

/// Tabs and line breaks would break the row layout; backslashes are doubled so the escapes stay readable.
fn escape(text: &str) -> String {
    if !text.contains(['\t', '\n', '\r', '\\']) {
        return text.to_owned();
    }
    text.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ColumnMeta;

    fn column(name: &str) -> ColumnMeta {
        ColumnMeta {
            name: name.into(),
            type_name: "text".into(),
            nullable: None,
            is_primary_key: false,
            source: None,
        }
    }

    #[test]
    fn rows_are_tab_separated_with_null_spelled_out() {
        let output = ReadOutput {
            columns: vec![column("id"), column("note")],
            rows: vec![
                vec![Cell::Int(1), Cell::Text("a\tb\nc".into())],
                vec![Cell::Int(2), Cell::Null],
            ],
            truncated: false,
        };
        assert_eq!(
            format_rows(&output, 100),
            "id (text)\tnote (text)\n1\ta\\tb\\nc\n2\tNULL\n(2 rows)"
        );
    }

    #[test]
    fn a_plan_is_compact_json() {
        let output = ReadOutput {
            columns: vec![column("QUERY PLAN")],
            rows: vec![vec![Cell::Json(
                "[ {\n  \"Plan\": { \"Node Type\": \"Result\" } } ]".into(),
            )]],
            truncated: false,
        };
        assert_eq!(format_plan(&output), r#"[{"Plan":{"Node Type":"Result"}}]"#);
    }

    #[test]
    fn a_huge_plan_is_cut() {
        let output = ReadOutput {
            columns: vec![column("QUERY PLAN")],
            rows: vec![vec![Cell::Text("é".repeat(MAX_TEXT_BYTES))]],
            truncated: false,
        };
        assert!(format_plan(&output).ends_with("(plan cut at the size limit)"));
    }

    #[test]
    fn long_values_are_cut() {
        let output = ReadOutput {
            columns: vec![column("t")],
            rows: vec![vec![Cell::Text("x".repeat(600))]],
            truncated: false,
        };
        let text = format_rows(&output, 100);
        assert!(text.contains(&format!("{}…", "x".repeat(500))));
        assert!(!text.contains(&"x".repeat(501)));
    }

    #[test]
    fn a_truncated_result_says_so() {
        let output = ReadOutput {
            columns: vec![column("t")],
            rows: vec![vec![Cell::Int(1)]],
            truncated: true,
        };
        assert!(format_rows(&output, 1).ends_with("raise `limit`)"));
    }
}
