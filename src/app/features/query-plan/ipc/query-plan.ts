/**
 * A statement's plan in one shape for every engine (Rust `plan::QueryPlan`). An engine that reports less
 * leaves fields null: SQLite has no rows, costs or times.
 */
export type QueryPlan = {
  /** The statement ran, and the steps carry real rows and times. */
  analyzed: boolean;
  analyze: AnalyzeSupport;
  /** Null when the engine's output could not be read as a tree; `raw` is then all there is. */
  root: PlanNode | null;
  /** The plan as the engine printed it. */
  raw: string;
  planningMs: number | null;
  executionMs: number | null;
  /** In the engine's own units. */
  totalCost: number | null;
  suggestions: IndexSuggestion[];
};

/**
 * Whether the plan can come with run times, which means running the statement. `notARead`: the statement
 * writes, so it is never run for a plan. `unsupported`: the engine reports no run times.
 */
export type AnalyzeSupport = 'available' | 'notARead' | 'unsupported';

/** One step of a plan and the steps that feed it (Rust `plan::PlanNode`). */
export type PlanNode = {
  /** Its position in the tree, from 0 at the root down; suggestions point at it. */
  id: number;
  /** As the engine names it: "Seq Scan", "Hash Join", "Sort". */
  operation: string;
  table: string | null;
  /** The name the statement gave the table, when it is not the table's own. */
  alias: string | null;
  index: string | null;
  /** What the step looks rows up or joins them by. */
  condition: string | null;
  /** What rows must pass after they are read. */
  filter: string | null;
  /** The sort key, the group key. */
  detail: string | null;
  /** Rows the planner expected, each time the step runs. */
  estimatedRows: number | null;
  cost: number | null;
  /** Rows the step returned, each time it ran. */
  actualRows: number | null;
  /** Time in the step and its inputs, over all its runs. */
  actualMs: number | null;
  loops: number | null;
  /** The step's own part of the statement's time (cost when it did not run), 0 to 1. */
  share: number | null;
  flags: PlanFlag[];
  children: PlanNode[];
};

/** Something about a step worth pointing at (Rust `plan::PlanFlag`). */
export type PlanFlag =
  | { kind: 'mostExpensive' }
  /** The planner's rows were off by `factor` (10 or more). */
  | { kind: 'misestimate'; factor: number; underestimated: boolean }
  /** Every row of a large table is read. */
  | { kind: 'fullScan'; tableRows: number }
  /** A sort or a hash wrote to disk. */
  | { kind: 'spillsToDisk' };

/** An index that would let a step stop reading its whole table (Rust `plan::IndexSuggestion`). Never run by Oxbow. */
export type IndexSuggestion = {
  nodeId: number;
  table: string;
  columns: string[];
  reason: 'filter' | 'join';
  /** The statement that creates it, ready to open in an editor. */
  statement: string;
};
