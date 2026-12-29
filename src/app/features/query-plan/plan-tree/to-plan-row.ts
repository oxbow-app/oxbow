import { PlanNode } from '@query-plan/ipc/query-plan';
import { flagText } from '@query-plan/format/flag-text';
import { formatPlanCost } from '@query-plan/format/format-plan-cost';
import { formatPlanCount } from '@query-plan/format/format-plan-count';
import { formatPlanTime } from '@query-plan/format/format-plan-time';
import { PlanRow } from '@query-plan/models/plan-row';

/** Shown where the engine reports nothing for a step. */
const NONE = '';
const PERCENT = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 });

/** The step `node` and the steps under it as rows of the tree; the steps in `collapsed` hide theirs. */
export function toPlanRow(node: PlanNode, collapsed: ReadonlySet<number>, depth = 0): PlanRow {
  const table = tableText(node);
  const sharePercent = node.share === null ? null : node.share * 100;
  return {
    value: String(node.id),
    id: node.id,
    depth,
    operation: node.operation,
    table,
    index: node.index,
    notes: notes(node),
    warnings: node.flags.map(flagText),
    mostExpensive: node.flags.some((flag) => flag.kind === 'mostExpensive'),
    sharePercent,
    shareText: sharePercent === null ? NONE : shareText(sharePercent),
    estimatedRows: text(node.estimatedRows, formatPlanCount),
    actualRows: text(node.actualRows, formatPlanCount),
    cost: text(node.cost, formatPlanCost),
    time: text(node.actualMs, formatPlanTime),
    loops: text(node.loops, formatPlanCount),
    label: table === null ? node.operation : `${node.operation} on ${table}`,
    expanded: !collapsed.has(node.id),
    children: node.children.map((child) => toPlanRow(child, collapsed, depth + 1)),
  };
}

function tableText(node: PlanNode): string | null {
  if (node.table === null) {
    return null;
  }
  return node.alias === null ? node.table : `${node.table} ${node.alias}`;
}

function notes(node: PlanNode): string[] {
  const lines: string[] = [];
  if (node.condition !== null) {
    lines.push(`Condition: ${node.condition}`);
  }
  if (node.filter !== null) {
    lines.push(`Filter: ${node.filter}`);
  }
  if (node.detail !== null) {
    lines.push(node.detail);
  }
  return lines;
}

/** A share that rounds to nothing still shows that the step took something. */
function shareText(percent: number): string {
  if (percent > 0 && percent < 1) {
    return '<1%';
  }
  return `${PERCENT.format(percent)}%`;
}

function text(value: number | null, format: (value: number) => string): string {
  return value === null ? NONE : format(value);
}
