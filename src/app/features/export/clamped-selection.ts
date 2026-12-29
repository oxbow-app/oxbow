import { CellRange } from '@results/grid/selection/models/cell-range';

/**
 * The selection limited to the rows the server returned (rows inserted in the grid but not saved are left
 * out), or null when nothing of it remains.
 */
export function clampedSelection(range: CellRange | null, rowCount: number): CellRange | null {
  if (range === null || range.top >= rowCount) {
    return null;
  }
  return { ...range, bottom: Math.min(range.bottom, rowCount - 1) };
}
