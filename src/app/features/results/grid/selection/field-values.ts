import { Row } from '@core/ipc/common/row';
import { GridValue } from '@shared/cells/grid-value';
import { InsertedRow } from '@row-edits/models/edit-state';

/**
 * The rows of the transposed grid before edits: per column, every record's original value, then the inserted
 * records' values. A column whose values did not change keeps its `previous` array, so editing an inserted
 * record re-renders only the transposed rows of the cells that changed.
 */
export function fieldValues(
  columnCount: number,
  rows: readonly Row[],
  inserted: readonly InsertedRow[],
  previous?: readonly GridValue[][],
): GridValue[][] {
  return Array.from({ length: columnCount }, (_, col) => {
    const values = [...rows.map((row) => row[col]), ...inserted.map((row) => row.values[col])];
    const kept = previous?.[col];
    return kept !== undefined && sameValues(kept, values) ? kept : values;
  });
}

function sameValues(a: readonly GridValue[], b: readonly GridValue[]): boolean {
  return a.length === b.length && a.every((value, index) => value === b[index]);
}
