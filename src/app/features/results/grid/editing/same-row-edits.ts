import { RowEdits } from '@row-edits/models/edit-state';

/** Whether two edit maps hold the same cell objects at the same indexes. */
export function sameRowEdits(a: RowEdits, b: RowEdits): boolean {
  return a.size === b.size && [...a].every(([index, cell]) => b.get(index) === cell);
}
