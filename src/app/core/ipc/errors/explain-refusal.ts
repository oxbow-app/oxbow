/**
 * Why a plan was not asked for (Rust `sql::ExplainRefusal`). `analyzeNeedsRead`: a plan with run times runs
 * the statement, so only a statement that reads gets one. `analyzeUnsupported`: the engine reports no run times.
 */
export type ExplainRefusal =
  'notOneStatement' | 'alreadyExplained' | 'analyzeNeedsRead' | 'analyzeUnsupported';
