//! `open_query`: SQL an agent leaves in a new editor tab of the window, without running it. The user reads it
//! and runs it with the connection's own user, so the SQL is summarized by what its statements do (the tab
//! says so up front) and refused when it names what the connection hides.

use std::sync::Arc;

use serde::Serialize;
use serde_json::{Value, json};

use crate::domain::EngineKind;
use crate::sql::{StatementKind, classify_statement, split_statements};

use super::hidden::HiddenObjects;
use super::hidden_query::{StatementUse, check_statement};

/// The longest script one call may open, in bytes: a migration fits, a dump does not.
pub const MAX_SCRIPT_BYTES: usize = 100_000;
/// The longest tab title, in characters; a longer one is cut.
const MAX_TITLE_CHARS: usize = 60;

/// What the statements of a script do, by the classifier that guards agent reads. `other` counts what it
/// does not classify (transaction control, `SET`, `CALL`, a read with a lock), which can do anything.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptSummary {
    pub reads: usize,
    pub writes: usize,
    pub schema_changes: usize,
    pub other: usize,
}

impl ScriptSummary {
    /// "2 reads, 1 schema change", leaving out what is zero.
    pub fn describe(&self) -> String {
        [
            (self.reads, "read", "reads"),
            (self.writes, "write", "writes"),
            (self.schema_changes, "schema change", "schema changes"),
            (self.other, "other statement", "other statements"),
        ]
        .iter()
        .filter(|(count, _, _)| *count > 0)
        .map(|(count, one, many)| format!("{count} {}", if *count == 1 { one } else { many }))
        .collect::<Vec<_>>()
        .join(", ")
    }

    /// Whether running the script can change something.
    pub fn only_reads(&self) -> bool {
        self.writes == 0 && self.schema_changes == 0 && self.other == 0
    }
}

/// SQL on its way to the window. Never logged as an event; the activity log keeps the SQL like a query's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryDraft {
    /// Unique while the app runs.
    pub id: String,
    /// The client's name from its `clientInfo` (`claude-code`), when it sent one.
    pub client: Option<String>,
    pub connection_id: String,
    pub connection_name: String,
    /// The connection's database; the window opens the tab only while its own session is on the same one.
    /// `None` when there is no other to be on (SQLite).
    pub database: Option<String>,
    /// The agent's name for the tab, if it gave one.
    pub title: Option<String>,
    pub sql: String,
    pub summary: ScriptSummary,
}

/// Hears every draft, to send it to the window.
pub type QueryDraftListener = Arc<dyn Fn(&QueryDraft) + Send + Sync>;

/// The summary of `sql`, or why it is not opened, in words for the model: empty, too long, or naming
/// something `hidden` hides. A statement that can change something is held to the write check.
pub fn summarize(
    engine: EngineKind,
    hidden: &HiddenObjects,
    sql: &str,
) -> Result<ScriptSummary, String> {
    if sql.len() > MAX_SCRIPT_BYTES {
        return Err(format!(
            "the SQL is {} bytes; open at most {MAX_SCRIPT_BYTES} per call",
            sql.len()
        ));
    }
    let statements = split_statements(engine, sql);
    if statements.is_empty() {
        return Err("the SQL has no statement".to_owned());
    }
    let mut summary = ScriptSummary::default();
    for (index, span) in statements.iter().enumerate() {
        let text = span.text(sql);
        let kind = classify_statement(engine, text).ok();
        let statement_use = match kind {
            Some(StatementKind::Read) => StatementUse::Read,
            _ => StatementUse::Write,
        };
        check_statement(hidden, engine, text, statement_use)
            .map_err(|reason| format!("statement {}: {reason}", index + 1))?;
        match kind {
            Some(StatementKind::Read) => summary.reads += 1,
            Some(StatementKind::Write) => summary.writes += 1,
            Some(StatementKind::Schema) => summary.schema_changes += 1,
            None => summary.other += 1,
        }
    }
    Ok(summary)
}

/// The agent's title, trimmed and cut to a tab's length; `None` when it gave none.
pub fn tab_title(raw: Option<&str>) -> Option<String> {
    let title = raw?.trim();
    if title.is_empty() {
        return None;
    }
    Some(title.chars().take(MAX_TITLE_CHARS).collect())
}

pub fn definition() -> Value {
    json!({
        "name": "open_query",
        "title": "Open SQL in Oxbow",
        "description": format!("Opens SQL in a new editor tab in Oxbow for the user to review, on a shared \
            connection the user set to allow it. Nothing runs: the user reads it and runs it themselves, if \
            they want, so use it for what agents may not run (schema changes, migrations, scripts of several \
            statements) or for a long query the user wants to keep working on. The tab says which agent sent \
            it and how many statements read, write or change the schema. It does not take the user's focus. \
            Statements that name a table or column hidden from agents are refused. At most \
            {MAX_SCRIPT_BYTES} bytes."),
        "inputSchema": {
            "type": "object",
            "properties": {
                "connection": {
                    "type": "string",
                    "description": "The connection's id or name, from list_connections.",
                },
                "sql": {
                    "type": "string",
                    "description": "One or more statements, separated as the engine expects.",
                },
                "title": {
                    "type": "string",
                    "description": "A short name for the tab, such as \"Add orders.shipped_at\" (optional).",
                },
            },
            "required": ["connection", "sql"],
            "additionalProperties": false,
        },
        "annotations": {
            "readOnlyHint": true,
            "idempotentHint": false,
            "openWorldHint": false,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::hidden::{HiddenColumn, HiddenTable};

    fn hiding_payments() -> HiddenObjects {
        HiddenObjects {
            tables: vec![HiddenTable {
                schema: "public".into(),
                table: "payments".into(),
            }],
            columns: vec![HiddenColumn {
                schema: "public".into(),
                table: "customers".into(),
                column: "email".into(),
            }],
        }
    }

    #[test]
    fn a_script_is_summarized_by_what_each_statement_does() {
        let sql = "SELECT 1; UPDATE orders SET total = 0; ALTER TABLE orders ADD shipped_at date; \
                   DROP TABLE old_orders; BEGIN; SELECT 2";
        let summary = summarize(EngineKind::Postgres, &HiddenObjects::default(), sql).unwrap();
        assert_eq!(
            summary,
            ScriptSummary {
                reads: 2,
                writes: 1,
                schema_changes: 2,
                other: 1,
            }
        );
        assert_eq!(
            summary.describe(),
            "2 reads, 1 write, 2 schema changes, 1 other statement"
        );
        assert!(!summary.only_reads());
    }

    #[test]
    fn a_read_with_a_lock_counts_as_other() {
        let summary = summarize(
            EngineKind::MySql,
            &HiddenObjects::default(),
            "SELECT * FROM orders FOR UPDATE",
        )
        .unwrap();
        assert_eq!(summary.other, 1);
        assert_eq!(summary.reads, 0);
    }

    #[test]
    fn a_statement_naming_a_hidden_table_is_refused_with_its_position() {
        let error = summarize(
            EngineKind::Postgres,
            &hiding_payments(),
            "SELECT 1;\nDROP TABLE payments;",
        )
        .unwrap_err();
        assert!(error.starts_with("statement 2:"), "{error}");
        assert!(error.contains("payments"), "{error}");
    }

    #[test]
    fn a_write_may_not_name_a_table_with_hidden_columns() {
        let error = summarize(
            EngineKind::Postgres,
            &hiding_payments(),
            "UPDATE customers SET name = 'x'",
        )
        .unwrap_err();
        assert!(error.contains("customers"), "{error}");
        assert!(
            summarize(
                EngineKind::Postgres,
                &hiding_payments(),
                "SELECT name FROM customers"
            )
            .is_ok()
        );
    }

    #[test]
    fn empty_and_oversized_scripts_are_refused() {
        let hidden = HiddenObjects::default();
        assert!(summarize(EngineKind::Sqlite, &hidden, "  -- nothing\n").is_err());
        let long = "SELECT 1;".repeat(MAX_SCRIPT_BYTES / 9 + 1);
        assert!(summarize(EngineKind::Sqlite, &hidden, &long).is_err());
    }

    #[test]
    fn a_title_is_trimmed_and_cut() {
        assert_eq!(tab_title(Some("  ")), None);
        assert_eq!(tab_title(None), None);
        assert_eq!(tab_title(Some(" Fix ")), Some("Fix".to_owned()));
        assert_eq!(
            tab_title(Some(&"x".repeat(100))).map(|title| title.chars().count()),
            Some(MAX_TITLE_CHARS)
        );
    }
}
