import { PlanNode } from '@query-plan/ipc/query-plan';

/** Whether any step under `node` comes with rows, a cost or a time; SQLite's plans have none. */
export function hasMeasures(node: PlanNode): boolean {
  const measured =
    node.estimatedRows !== null ||
    node.cost !== null ||
    node.actualRows !== null ||
    node.actualMs !== null;
  return measured || node.children.some(hasMeasures);
}
