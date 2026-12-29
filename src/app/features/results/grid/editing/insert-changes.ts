import { ColumnValue, PendingChange } from '@row-edits/ipc/pending-change';
import { GridValue } from '@shared/cells/grid-value';

/**
 * One insert per row of a selection, for "Copy as INSERT": each row gives the `columns` it shows, in order; a
 * cell of an inserted row still at its column default is left out, as saving it would.
 */
export function insertChanges(
  rows: readonly (readonly GridValue[])[],
  columns: readonly string[],
): PendingChange[] {
  return rows.map((row) => ({
    kind: 'insert',
    values: row.flatMap((cell, index): ColumnValue[] =>
      cell === undefined ? [] : [[columns[index], cell]],
    ),
  }));
}
