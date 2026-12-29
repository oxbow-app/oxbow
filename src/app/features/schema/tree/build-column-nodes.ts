import { ColumnMeta } from '@core/ipc/common/column-meta';
import { BuildContext } from '@schema/models/build-context';
import { ColumnsState } from '@schema/models/build-context';
import { TreeNode } from '@schema/models/tree-node-base';
import { nodeId } from './node-id';
import { splitLabel } from './split-label';

function typeLabelOf(column: ColumnMeta): string {
  return column.nullable === false ? `${column.typeName}, not null` : column.typeName;
}

/**
 * The rows under a table: a status row while loading or failed, otherwise its columns. While filtering,
 * a table whose own name did not match keeps only the columns that did.
 */
export function buildColumnNodes(
  schema: string,
  table: string,
  state: ColumnsState | undefined,
  context: BuildContext,
  depth: number,
  tableNameMatches: boolean,
): TreeNode[] {
  const tableId = nodeId.table(schema, table);
  if (state === undefined || state.status === 'loading' || state.status === 'error') {
    return [
      {
        type: 'status',
        status: state?.status === 'error' ? 'error' : 'loading',
        tableId,
        id: nodeId.status(schema, table),
        label: state?.status === 'error' ? 'Couldn’t load columns' : 'Loading columns…',
        segments: [],
        depth,
        expandable: false,
        expanded: false,
        children: [],
      },
    ];
  }
  const showAll = context.needle === '' || tableNameMatches;
  return state.columns
    .filter((column) => showAll || column.name.toLowerCase().includes(context.needle))
    .map((column) => ({
      type: 'column',
      column,
      typeLabel: typeLabelOf(column),
      id: nodeId.column(schema, table, column.name),
      label: column.name,
      segments: splitLabel(column.name, context.needle),
      depth,
      expandable: false,
      expanded: false,
      children: [],
    }));
}
