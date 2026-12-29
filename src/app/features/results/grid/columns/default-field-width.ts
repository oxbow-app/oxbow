import { ColumnMeta } from '@core/ipc/common/column-meta';
import { columnHeaderWidth } from '@results/grid/columns/column-header-width';

const MAX_WIDTH = 280;
const MIN_WIDTH = 120;

/** A starting width for the transposed grid's first column, which shows every column's label. */
export function defaultFieldWidth(columns: readonly ColumnMeta[]): number {
  const widest = Math.max(MIN_WIDTH, ...columns.map(columnHeaderWidth));
  return Math.round(Math.min(MAX_WIDTH, widest));
}
