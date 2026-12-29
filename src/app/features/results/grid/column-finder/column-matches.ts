import { ColumnMeta } from '@core/ipc/common/column-meta';

/**
 * The indexes of the columns whose name holds `query` (ignoring case), in the result's order. None for an empty
 * query, so an empty find bar marks nothing.
 */
export function columnMatches(columns: readonly ColumnMeta[], query: string): number[] {
  const needle = query.trim().toLowerCase();
  if (needle === '') {
    return [];
  }
  return columns.flatMap((column, col) =>
    column.name.toLowerCase().includes(needle) ? [col] : [],
  );
}
