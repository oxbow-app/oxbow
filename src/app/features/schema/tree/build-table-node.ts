import { TableNode } from '@core/ipc/sessions/schema/schema-tree';
import { BuildContext } from '@schema/models/build-context';
import { TableItem } from '@schema/models/tree-node-base';
import { buildColumnNodes } from './build-column-nodes';
import { nodeId } from './node-id';
import { splitLabel } from './split-label';

/** A table or view row, or undefined when the filter hides it. */
export function buildTableNode(
  schema: string,
  node: TableNode,
  context: BuildContext,
  depth: number,
): TableItem | undefined {
  const id = nodeId.table(schema, node.name);
  const state = context.columns[id];
  const nameMatches = context.needle === '' || node.name.toLowerCase().includes(context.needle);
  const columnMatches =
    context.needle !== '' &&
    state?.status === 'loaded' &&
    state.columns.some((column) => column.name.toLowerCase().includes(context.needle));
  if (!nameMatches && !columnMatches) {
    return undefined;
  }
  const expanded = context.expanded.has(id) || (columnMatches && !nameMatches);
  return {
    type: 'table',
    schema,
    table: node.name,
    kind: node.kind,
    columnCount: state?.status === 'loaded' ? state.columns.length : undefined,
    id,
    label: node.name,
    segments: splitLabel(node.name, context.needle),
    depth,
    expandable: true,
    expanded,
    children: expanded
      ? buildColumnNodes(schema, node.name, state, context, depth + 1, nameMatches)
      : [],
  };
}
