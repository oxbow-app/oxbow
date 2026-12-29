//! Asking a session for a statement's plan: the engine's own statement runs, its output is read into the
//! common tree, and the tables the plan scans in full are looked up to tell the large ones and suggest
//! indexes for them.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use crate::domain::{Cell, ColumnMeta, DriverError, EngineKind, Row};
use crate::drivers::{BatchSink, SinkFlow};
use crate::sessions::{CatalogReader, SessionError, SessionPool, StatementRunner};
use crate::sql::{ExplainRefusal, PlanFormat, analyze_refusal, plan_statement};

use super::alias::table_of_alias;
use super::highlight::{for_each, highlight};
use super::model::{AnalyzeSupport, PlanFlag, PlanNode, QueryPlan};
use super::parsed::ParsedPlan;
use super::sqlite::PlanRow;
use super::suggest::{TableFacts, suggest};
use super::{mysql_json, mysql_tree, postgres, sqlite};

/// A table read in full is worth pointing at from this many rows on.
const LARGE_TABLE_ROWS: f64 = 10_000.0;
/// Tables looked up for one plan, so a plan over many tables does not turn into as many catalog reads.
const MAX_TABLES: usize = 6;

/// Why a plan could not be shown.
#[derive(Debug, thiserror::Error)]
pub enum ExplainError {
    #[error(transparent)]
    Refused(#[from] ExplainRefusal),
    #[error(transparent)]
    Session(#[from] SessionError),
}

/// The plan of `sql`, one statement, on the session. With `analyze` the statement runs (only a read may);
/// without it nothing does. `default_schema` is where the statement's unqualified tables live, to look up
/// the ones it scans in full; without it the plan comes with no table sizes and no suggestions.
pub async fn explain(
    pool: &SessionPool,
    runner: &StatementRunner,
    catalog: &CatalogReader,
    session_id: &str,
    sql: &str,
    analyze: bool,
    default_schema: Option<&str>,
) -> Result<QueryPlan, ExplainError> {
    let engine = pool.engine(session_id)?;
    let statement = plan_statement(engine, sql, analyze)?;
    let sink = PlanRows::default();
    runner
        .run_unbuffered(session_id, &statement.sql, &sink)
        .await?;
    let (parsed, raw) = read(statement.format, &sink.into_rows());
    let mut plan = QueryPlan {
        analyzed: analyze,
        analyze: analyze_support(engine, sql),
        root: None,
        raw,
        planning_ms: parsed.planning_ms,
        execution_ms: parsed.execution_ms,
        total_cost: parsed.total_cost,
        suggestions: Vec::new(),
    };
    let Some(mut root) = parsed.root else {
        return Ok(plan);
    };
    highlight(&mut root, analyze, parsed.own_costs);
    if let Some(schema) = default_schema {
        let lookup = TableLookup {
            catalog,
            session_id,
            engine,
            sql,
            schema,
        };
        let facts = lookup.flag_large_scans(&mut root).await;
        plan.suggestions = suggest(engine, &root, analyze, &facts);
    }
    plan.root = Some(root);
    Ok(plan)
}

fn analyze_support(engine: EngineKind, sql: &str) -> AnalyzeSupport {
    match analyze_refusal(engine, sql) {
        None => AnalyzeSupport::Available,
        Some(ExplainRefusal::AnalyzeUnsupported) => AnalyzeSupport::Unsupported,
        Some(_) => AnalyzeSupport::NotARead,
    }
}

/// The plan in `rows` and its text as the engine printed it. A plan that cannot be read still has its text.
fn read(format: PlanFormat, rows: &[Row]) -> (ParsedPlan, String) {
    if format == PlanFormat::SqliteRows {
        let steps: Vec<PlanRow> = rows.iter().filter_map(|row| sqlite_row(row)).collect();
        let parsed = sqlite::parse(&steps).unwrap_or_default();
        return (parsed, sqlite::raw_text(&steps));
    }
    let lines: Vec<&str> = rows
        .iter()
        .filter_map(|row| cell_text(row.first()?))
        .collect();
    let raw = lines.join("\n");
    let parsed = match format {
        PlanFormat::PostgresJson => postgres::parse(&raw),
        PlanFormat::MySqlJson => mysql_json::parse(&raw),
        PlanFormat::MySqlTree => mysql_tree::parse(&raw),
        PlanFormat::SqliteRows => None,
    };
    (parsed.unwrap_or_default(), raw)
}

fn sqlite_row(row: &[Cell]) -> Option<PlanRow> {
    let [Cell::Int(id), Cell::Int(parent), _, detail] = row else {
        return None;
    };
    Some(PlanRow {
        id: *id,
        parent: *parent,
        detail: cell_text(detail)?.to_owned(),
    })
}

fn cell_text(cell: &Cell) -> Option<&str> {
    match cell {
        Cell::Text(text) | Cell::Json(text) => Some(text),
        Cell::Other { text, .. } => Some(text),
        _ => None,
    }
}

/// Keeps every row of the plan statement; a plan is a handful of rows at most.
#[derive(Default)]
struct PlanRows {
    rows: Mutex<Vec<Row>>,
}

impl PlanRows {
    fn into_rows(self) -> Vec<Row> {
        self.rows
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl BatchSink for PlanRows {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        self.rows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(rows);
        Ok(SinkFlow::Continue)
    }
}

/// Looks up the tables a plan scans in full.
struct TableLookup<'a> {
    catalog: &'a CatalogReader,
    session_id: &'a str,
    engine: EngineKind,
    sql: &'a str,
    schema: &'a str,
}

impl TableLookup<'_> {
    /// Flags the steps that read every row of a large table, and returns what is known about those
    /// tables by step id. A table that cannot be found or sized is left alone: the plan is still right
    /// without the flag.
    async fn flag_large_scans(&self, root: &mut PlanNode) -> HashMap<u32, TableFacts> {
        let mut scans: Vec<(u32, String)> = Vec::new();
        for_each(root, &mut |node| {
            if let Some(table) = node.table.as_ref().filter(|_| node.full_scan) {
                scans.push((node.id, table.clone()));
            }
        });
        let mut by_name: HashMap<String, Option<TableFacts>> = HashMap::new();
        for (_, name) in &scans {
            if by_name.len() >= MAX_TABLES || by_name.contains_key(name) {
                continue;
            }
            by_name.insert(name.clone(), self.large_table(name).await);
        }
        let mut facts = HashMap::new();
        for_each(root, &mut |node| {
            let Some(name) = node.table.clone().filter(|_| node.full_scan) else {
                return;
            };
            let Some(Some(table)) = by_name.get(&name) else {
                return;
            };
            if table.table != name {
                node.alias = Some(name);
                node.table = Some(table.table.clone());
            }
            node.flags.push(PlanFlag::FullScan {
                table_rows: table.rows,
            });
            facts.insert(node.id, table.clone());
        });
        facts
    }

    /// The table a plan calls `name`, when it is large: `name` itself, or the table the statement gave
    /// that alias (MySQL, MariaDB and SQLite print the alias).
    async fn large_table(&self, name: &str) -> Option<TableFacts> {
        let (table, rows) = match self.estimated_rows(name).await {
            Some(rows) => (name.to_owned(), rows),
            None => {
                let table = table_of_alias(self.engine, self.sql, name)?;
                let rows = self.estimated_rows(&table).await?;
                (table, rows)
            }
        };
        if rows < LARGE_TABLE_ROWS {
            return None;
        }
        let structure = self
            .catalog
            .table_structure(self.session_id, self.schema, &table)
            .await
            .inspect_err(|error| log::debug!("no structure for a scanned table: {error}"))
            .ok()?;
        Some(TableFacts {
            schema: self.schema.to_owned(),
            table,
            rows,
            columns: structure
                .columns
                .into_iter()
                .map(|column| column.name)
                .collect(),
            indexes: structure.indexes,
        })
    }

    async fn estimated_rows(&self, table: &str) -> Option<f64> {
        let rows = self
            .catalog
            .estimate_table_rows(self.session_id, self.schema, table)
            .await
            .inspect_err(|error| log::debug!("no row estimate for a scanned table: {error}"))
            .ok()??;
        // Table sizes are far below 2^53, where an integer stops fitting a float exactly.
        #[expect(
            clippy::cast_precision_loss,
            reason = "a row estimate, compared with a threshold and shown rounded"
        )]
        Some(rows as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_rows(lines: &[&str]) -> Vec<Row> {
        lines
            .iter()
            .map(|line| vec![Cell::Text((*line).to_owned())])
            .collect()
    }

    #[test]
    fn a_json_plan_is_read_from_its_one_cell() {
        let json = include_str!("fixtures/postgres-join.json");
        let (parsed, raw) = read(PlanFormat::PostgresJson, &[vec![Cell::Json(json.into())]]);
        assert_eq!(raw, json);
        assert_eq!(parsed.root.unwrap().operation, "Sort");
    }

    #[test]
    fn a_tree_plan_over_several_rows_is_read_as_one_text() {
        let rows = text_rows(&[
            "-> Filter: (t.a = 1)  (cost=1 rows=1)",
            "    -> Table scan on t  (cost=1 rows=3)",
        ]);
        let (parsed, raw) = read(PlanFormat::MySqlTree, &rows);
        assert_eq!(raw.lines().count(), 2);
        assert_eq!(parsed.root.unwrap().children.len(), 1);
    }

    #[test]
    fn sqlite_rows_become_steps_and_a_drawn_tree() {
        let rows = vec![vec![
            Cell::Int(2),
            Cell::Int(0),
            Cell::Int(0),
            Cell::Text("SCAN orders".into()),
        ]];
        let (parsed, raw) = read(PlanFormat::SqliteRows, &rows);
        assert_eq!(raw, "QUERY PLAN\n`--SCAN orders\n");
        assert_eq!(parsed.root.unwrap().table.as_deref(), Some("orders"));
    }

    #[test]
    fn output_that_is_not_a_plan_keeps_its_text_and_has_no_tree() {
        let (parsed, raw) = read(PlanFormat::MySqlJson, &text_rows(&["not json"]));
        assert_eq!(raw, "not json");
        assert_eq!(parsed.root, None);
    }

    #[test]
    fn run_times_are_offered_for_reads_only_and_never_on_sqlite() {
        let pg = EngineKind::Postgres;
        assert_eq!(analyze_support(pg, "SELECT 1"), AnalyzeSupport::Available);
        assert_eq!(
            analyze_support(pg, "DELETE FROM orders"),
            AnalyzeSupport::NotARead
        );
        assert_eq!(
            analyze_support(EngineKind::Sqlite, "SELECT 1"),
            AnalyzeSupport::Unsupported
        );
    }
}
