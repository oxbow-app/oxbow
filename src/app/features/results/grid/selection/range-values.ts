import { GridValue } from '@shared/cells/grid-value';
import { EditBuffer } from '@row-edits/edit-buffer';
import { CellRange } from '@results/grid/selection/models/cell-range';

/** The current values (edits included) of a range, row by row. */
export function rangeValues(buffer: EditBuffer, range: CellRange): GridValue[][] {
  const rows: GridValue[][] = [];
  for (let row = range.top; row <= range.bottom; row++) {
    const values: GridValue[] = [];
    for (let col = range.left; col <= range.right; col++) {
      values.push(buffer.valueAt(row, col));
    }
    rows.push(values);
  }
  return rows;
}
