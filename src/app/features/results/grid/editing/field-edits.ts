import { GridValue } from '@shared/cells/grid-value';
import { RowEdits } from '@row-edits/models/edit-state';
import { sameRowEdits } from '@results/grid/editing/same-row-edits';

/**
 * The edit buffer's edits turned around for the transposed grid: per column, the edited cells by record.
 * A column whose edits did not change keeps its `previous` map, so only the transposed rows that changed
 * re-render.
 */
export function fieldEdits(
  columnCount: number,
  edits: ReadonlyMap<number, RowEdits>,
  previous: readonly (RowEdits | undefined)[] | undefined,
): (RowEdits | undefined)[] {
  const byColumn = Array.from({ length: columnCount }, () => new Map<number, GridValue>());
  for (const [row, cells] of edits) {
    for (const [col, cell] of cells) {
      byColumn[col]?.set(row, cell);
    }
  }
  return byColumn.map((cells, col) => {
    if (cells.size === 0) {
      return undefined;
    }
    const kept = previous?.[col];
    return kept !== undefined && sameRowEdits(kept, cells) ? kept : cells;
  });
}
