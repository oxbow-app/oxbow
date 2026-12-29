import { DragEntry } from '@shared/folder-list/models/drag-entry';
import { DropRow } from '@shared/folder-list/models/drop-target';

/** Whether a drag of `dragged` takes `row` along: its own row, and a dragged group's items too. */
export function isDraggedRow(row: DropRow, dragged: DragEntry): boolean {
  if (dragged.kind === 'group') {
    return (row.isGroup && row.id === dragged.id) || row.groupId === dragged.id;
  }
  return !row.isGroup && row.id === dragged.id;
}
