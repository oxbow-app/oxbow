import { DragEntry } from '@shared/folder-list/models/drag-entry';
import { isDraggedRow } from '@shared/folder-list/is-dragged-row';
import { DropRow } from '@shared/folder-list/models/drop-target';

/** The rows left once the dragged ones are taken out, and the space the dragged ones took. */
export type CollapsedRows = {
  /** The other rows, those below the dragged ones moved up to close the space. */
  rows: DropRow[];
  /** Where the dragged rows started. */
  top: number;
  /** Their height plus one gap between rows: how far the rows below them move up. */
  pitch: number;
};

/**
 * `rows` as they would lie with the dragged row (and a dragged group's items) taken out, `gap` being the
 * space between two rows. Null when the dragged row is not among them.
 */
export function collapseRows(
  rows: readonly DropRow[],
  dragged: DragEntry,
  gap: number,
): CollapsedRows | null {
  const block = rows.filter((row) => isDraggedRow(row, dragged));
  const first = block.at(0);
  const last = block.at(-1);
  if (first === undefined || last === undefined) {
    return null;
  }
  const pitch = last.bottom - first.top + gap;
  const others = rows
    .filter((row) => !isDraggedRow(row, dragged))
    .map((row) =>
      row.top > first.top ? { ...row, top: row.top - pitch, bottom: row.bottom - pitch } : row,
    );
  return { rows: others, top: first.top, pitch };
}
