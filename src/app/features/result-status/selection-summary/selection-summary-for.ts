import { Cell } from '@core/ipc/common/cell';
import { Row } from '@core/ipc/common/row';
import { CellRange } from '@results/grid/selection/models/cell-range';
import { SelectionSummary } from '@result-status/selection-summary/models/selection-summary';
import { selectionNumbers } from '@result-status/selection-summary/selection-numbers';

/**
 * The summary of a selection over the loaded rows of a page, or `null` for a single cell (there is nothing
 * to add up). Rows of the range past the loaded ones (rows being inserted) are left out.
 */
export function selectionSummaryFor(
  rows: readonly Row[],
  range: CellRange | null,
): SelectionSummary | null {
  if (range === null || (range.top === range.bottom && range.left === range.right)) {
    return null;
  }
  const values: Cell[] = [];
  const bottom = Math.min(range.bottom, rows.length - 1);
  for (let row = range.top; row <= bottom; row++) {
    for (let col = range.left; col <= range.right; col++) {
      const value = rows[row][col];
      if (value !== undefined && value.type !== 'null') {
        values.push(value);
      }
    }
  }
  return { count: values.length, numbers: selectionNumbers(values) };
}
