import { ColumnMeta } from '@core/ipc/common/column-meta';
import { columnHeaderWidth } from '@results/grid/columns/column-header-width';
import { columnValueWidth } from '@results/grid/columns/column-value-width';

const MAX_WIDTH = 360;
const MIN_WIDTH = 64;

/** A starting width for a column, from its header and the usual size of its values at `fontSize`. */
export function defaultColumnWidth(column: ColumnMeta, fontSize: number): number {
  const width = Math.max(MIN_WIDTH, columnHeaderWidth(column), columnValueWidth(column, fontSize));
  return Math.round(Math.min(MAX_WIDTH, width));
}
