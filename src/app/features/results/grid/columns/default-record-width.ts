import { ColumnMeta } from '@core/ipc/common/column-meta';
import { columnValueWidth } from '@results/grid/columns/column-value-width';

const MAX_WIDTH = 280;
const MIN_WIDTH = 96;

/** A starting width for every record column of the transposed grid: its widest typical value at `fontSize`. */
export function defaultRecordWidth(columns: readonly ColumnMeta[], fontSize: number): number {
  const widest = Math.max(
    MIN_WIDTH,
    ...columns.map((column) => columnValueWidth(column, fontSize)),
  );
  return Math.round(Math.min(MAX_WIDTH, widest));
}
