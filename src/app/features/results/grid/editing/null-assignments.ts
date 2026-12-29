import { ColumnMeta } from '@core/ipc/common/column-meta';
import { CellAssignment } from '@row-edits/models/cell-assignment';
import { CellRange } from '@results/grid/selection/models/cell-range';

/** NULL for every cell of a range, skipping columns declared NOT NULL. */
export function nullAssignments(
  range: CellRange,
  columns: readonly ColumnMeta[],
): CellAssignment[] {
  const assignments: CellAssignment[] = [];
  for (let row = range.top; row <= range.bottom; row++) {
    for (let col = range.left; col <= range.right; col++) {
      if (columns[col]?.nullable !== false) {
        assignments.push({ row, col, cell: { type: 'null' } });
      }
    }
  }
  return assignments;
}
