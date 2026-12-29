//! The plan of a statement in one shape for every engine. An engine that reports less leaves fields empty:
//! SQLite has no rows, costs or times, only the operations.

use serde::Serialize;

/// A statement's plan, as the Plan tab shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryPlan {
    /// The statement ran and the nodes carry real rows and times.
    pub analyzed: bool,
    /// Whether the plan could be asked again with run times.
    pub analyze: AnalyzeSupport,
    /// The plan's tree; `None` when the engine's output could not be read, and then `raw` is all there is.
    pub root: Option<PlanNode>,
    /// The plan as the engine printed it, for Copy.
    pub raw: String,
    pub planning_ms: Option<f64>,
    pub execution_ms: Option<f64>,
    /// The cost of the whole statement, in the engine's own units.
    pub total_cost: Option<f64>,
    pub suggestions: Vec<IndexSuggestion>,
}

/// Whether a statement's plan can come with run times, which means running the statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AnalyzeSupport {
    Available,
    /// The statement writes, or could not be told to only read: it is never run for a plan.
    NotARead,
    /// The engine reports no run times.
    Unsupported,
}

/// One step of a plan and the steps that feed it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanNode {
    /// Its position in the tree, counted from 0 from the root down; suggestions point at it.
    pub id: u32,
    /// What the step does, as the engine names it (`Seq Scan`, `Hash Join`, `Sort`).
    pub operation: String,
    pub table: Option<String>,
    /// The name the statement gave the table, when it differs from the table's.
    pub alias: Option<String>,
    pub index: Option<String>,
    /// What the step looks rows up or joins them by.
    pub condition: Option<String>,
    /// What rows must pass after they are read.
    pub filter: Option<String>,
    /// Anything else worth a line: the sort key, the group key.
    pub detail: Option<String>,
    /// Rows the planner expected from the step, each time it runs.
    pub estimated_rows: Option<f64>,
    /// The step's cost in the engine's units: with its inputs in PostgreSQL and in MySQL's tree, its own in
    /// MySQL's and MariaDB's JSON.
    pub cost: Option<f64>,
    /// Rows the step returned, each time it ran.
    pub actual_rows: Option<f64>,
    /// Time spent in the step and its inputs, over all its runs.
    pub actual_ms: Option<f64>,
    pub loops: Option<f64>,
    /// The step's own part of the statement's time (cost when it did not run), from 0 to 1; `None` when
    /// the engine reports neither.
    pub share: Option<f64>,
    pub flags: Vec<PlanFlag>,
    pub children: Vec<PlanNode>,

    /// Reads every row of its table.
    #[serde(skip)]
    pub(super) full_scan: bool,
    /// A sort or a hash that did not fit in memory.
    #[serde(skip)]
    pub(super) spills: bool,
    /// Rows the planner expects to pass the step's filter; `None` when it has no filter or did not
    /// estimate it.
    #[serde(skip)]
    pub(super) filtered_rows: Option<f64>,
}

/// Something about a step worth pointing at.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PlanFlag {
    /// The step with the largest share of the statement.
    MostExpensive,
    /// The planner's rows were off by `factor` (10 or more); `underestimated` when more rows came than expected.
    Misestimate { factor: f64, underestimated: bool },
    /// Every row of a large table is read; `table_rows` is the table's estimated size.
    FullScan { table_rows: f64 },
    /// A sort or a hash wrote to disk.
    SpillsToDisk,
}

/// An index that would let a step stop reading its whole table. Never run by Oxbow.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexSuggestion {
    /// The step it helps ([`PlanNode::id`]).
    pub node_id: u32,
    pub table: String,
    pub columns: Vec<String>,
    pub reason: SuggestionReason,
    /// The `CREATE INDEX`, ready to open in an editor.
    pub statement: String,
}

/// What the suggested index serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SuggestionReason {
    Filter,
    Join,
}
