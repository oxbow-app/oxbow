import { DragEntry } from '@shared/folder-list/models/drag-entry';
import { collapseRows } from '@shared/folder-list/collapse-rows';
import { DropPreview, RowShifts } from '@shared/folder-list/models/drop-preview';
import { DropRow, DropTarget } from '@shared/folder-list/models/drop-target';

/**
 * How the list looks while `dragged` is over `target`: the rows below its old place move up to close it, the rows
 * from the gap down move back to open it, and the placeholder slides into the gap. With no target everything
 * stays, the placeholder marking the row's own place. Into a folded group there is no gap: the placeholder goes
 * under the group's header, hidden, so a drop animates the row into the header.
 */
export function dropPreview(
  rows: readonly DropRow[],
  dragged: DragEntry,
  target: DropTarget | null,
  gap: number,
): DropPreview {
  const inGroup = rows.some((row) => !row.isGroup && row.id === dragged.id && row.groupId !== null);
  const ownDepth = dragged.kind === 'item' && inGroup ? 1 : 0;
  const still: DropPreview = {
    shifts: { items: {}, groups: {} },
    gap: { shift: 0, depth: ownDepth, hidden: false },
  };
  const collapsed = collapseRows(rows, dragged, gap);
  if (target === null || collapsed === null) {
    return still;
  }
  const shifts = shiftsOf(rows, collapsed.rows, target, collapsed.pitch);
  if (target.gap !== null) {
    const { top, depth } = target.gap;
    return { shifts, gap: { shift: top - collapsed.top, depth, hidden: false } };
  }
  const groupId = target.kind === 'into' ? target.groupId : null;
  const header = collapsed.rows.find((row) => row.isGroup && row.id === groupId);
  const shift = header === undefined ? 0 : header.top - collapsed.top;
  return { shifts, gap: { shift, depth: 0, hidden: true } };
}

/**
 * How far each row moves from where it is laid out (`rows`) to where it shows: where it lies without the dragged
 * rows (`collapsed`, in the same order), one `pitch` lower from the gap down.
 */
function shiftsOf(
  rows: readonly DropRow[],
  collapsed: readonly DropRow[],
  target: DropTarget,
  pitch: number,
): RowShifts {
  const laidOut = new Map(rows.map((row) => [keyOf(row), row.top]));
  const shiftOf = (row: DropRow): [string, number] => {
    const opened = target.gap !== null && row.top >= target.gap.top ? pitch : 0;
    return [row.id, row.top + opened - (laidOut.get(keyOf(row)) ?? row.top)];
  };
  return {
    items: Object.fromEntries(collapsed.filter((row) => !row.isGroup).map(shiftOf)),
    groups: Object.fromEntries(collapsed.filter((row) => row.isGroup).map(shiftOf)),
  };
}

/** A key that tells a group from an item with the same id. */
function keyOf(row: DropRow): string {
  return `${row.isGroup ? 'group' : 'item'}:${row.id}`;
}
