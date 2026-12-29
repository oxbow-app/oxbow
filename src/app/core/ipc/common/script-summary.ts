/**
 * What the statements of an agent's SQL do (Rust `mcp::ScriptSummary`), by the classifier that guards agent reads.
 * `other` counts what it does not classify (transaction control, `SET`, `CALL`), which can do anything.
 */
export type ScriptSummary = {
  readonly reads: number;
  readonly writes: number;
  readonly schemaChanges: number;
  readonly other: number;
};
