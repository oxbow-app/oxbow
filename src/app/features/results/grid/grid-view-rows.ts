import { Row } from '@core/ipc/common/row';
import { EditBuffer } from '@row-edits/edit-buffer';
import { GridViewRow } from '@results/grid/models/grid-view-row';

/** The rows the grid renders: the page's rows with their edits and delete marks, then the inserted rows. */
export function gridViewRows(
  rows: readonly Row[],
  buffer: EditBuffer,
  rowOffset: number,
): GridViewRow[] {
  const edits = buffer.edits();
  const deleted = buffer.deleted();
  const pageRows = rows.map((values, row): GridViewRow => ({
    values,
    edits: edits.get(row),
    label: String(rowOffset + row + 1),
    state: deleted.has(row) ? 'deleted' : 'clean',
  }));
  const inserted = buffer.inserted().map((row): GridViewRow => ({
    values: row.values,
    edits: undefined,
    label: '+',
    state: 'inserted',
  }));
  return [...pageRows, ...inserted];
}
