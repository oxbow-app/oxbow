/** One step of a plan as the tree draws it: every value already formatted. */
export type PlanRow = {
  /** The step's id as the tree item's value. */
  value: string;
  id: number;
  depth: number;
  operation: string;
  /** "plan_orders o": the table and the alias the statement gave it. */
  table: string | null;
  index: string | null;
  /** The step's condition, filter and sort or group key, each on a line: "Filter: (status = 'x')". */
  notes: readonly string[];
  /** What is worth pointing at: "Reads all 40,000 rows of the table". */
  warnings: readonly string[];
  /** Whether the step has the largest share of the statement. */
  mostExpensive: boolean;
  /** The step's own share of the statement, 0 to 100; null when the engine reports no cost or time. */
  sharePercent: number | null;
  shareText: string;
  estimatedRows: string;
  actualRows: string;
  cost: string;
  time: string;
  loops: string;
  /** What a screen reader says for the step. */
  label: string;
  expanded: boolean;
  children: readonly PlanRow[];
};
