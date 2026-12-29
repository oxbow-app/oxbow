import { DragEntry } from '@shared/folder-list/models/drag-entry';
import { collapseRows } from '@shared/folder-list/collapse-rows';
import { ListMove } from '@shared/folder-list/models/list-move';
import { DropRow, DropTarget } from '@shared/folder-list/models/drop-target';

/** Of a group header's height, the share at its top and at its bottom that drops next to the group, not into it. */
const HEADER_EDGE = 0.25;

/**
 * Where `dragged` lands with the pointer at `y`, over `rows` (the draggable rows in the order they show, `gap`
 * apart). The pointer is read against the list as it would be without the dragged row, which does not depend on
 * where the preview opens its gap, so the target never flickers between two places.
 *
 * - On a group's header, an item goes into the group, at its end (an open group shows the gap there). The
 *   header's top edge drops it before the group; its bottom edge drops it first in the group when the group is
 *   open, or after it when folded.
 * - On an item row, the upper half drops before it and the lower half after it, in the row's own group or
 *   at the top level. A gap between rows counts as the lower part of the row above it.
 * - Below the last row, the item or group goes at the end of the top level, outside any group.
 * - A group only moves among the top-level items: over a group's items it lands before or after that group.
 *
 * Null where the row would stay where it is (the placeholder then marks its own place), or with no other rows.
 */
export function resolveDrop(
  rows: readonly DropRow[],
  dragged: DragEntry,
  y: number,
  gap: number,
): DropTarget | null {
  const others = collapseRows(rows, dragged, gap)?.rows ?? [];
  const target = targetAmong(others, dragged, y, gap);
  if (target?.kind === 'between' && isHome(rows, dragged, target.move)) {
    return null;
  }
  return target;
}

/** The target among the rows other than the dragged ones, as they lie without them. */
function targetAmong(
  rows: readonly DropRow[],
  dragged: DragEntry,
  y: number,
  gap: number,
): DropTarget | null {
  const last = rows.at(-1);
  if (last === undefined) {
    return null;
  }
  const siblings = (groupId: string | null): DropRow[] =>
    rows.filter((row) => row.groupId === groupId);
  const indexOf = (target: DropRow): number => siblings(target.groupId).indexOf(target);
  /** The bottom of a group's header and its items; a item's own bottom. */
  const blockBottom = (row: DropRow): number =>
    siblings(row.isGroup ? row.id : row.groupId).at(-1)?.bottom ?? row.bottom;
  const between = (groupId: string | null, index: number, top: number): DropTarget => ({
    kind: 'between',
    move: moveOf(dragged, groupId, index),
    gap: { top, depth: groupId === null ? 0 : 1 },
  });

  if (y > last.bottom) {
    return between(null, siblings(null).length, last.bottom + gap);
  }
  const row = [...rows].reverse().find((candidate) => candidate.top <= y) ?? rows[0];

  if (dragged.kind === 'group') {
    const header =
      rows.find((candidate) => candidate.isGroup && candidate.id === row.groupId) ?? row;
    const bottom = header.isGroup ? blockBottom(header) : header.bottom;
    const before = y < (header.top + bottom) / 2;
    return between(null, indexOf(header) + (before ? 0 : 1), before ? header.top : bottom + gap);
  }

  if (row.isGroup) {
    const edge = (row.bottom - row.top) * HEADER_EDGE;
    if (y < row.top + edge) {
      return between(null, indexOf(row), row.top);
    }
    if (y <= row.bottom - edge) {
      return {
        kind: 'into',
        groupId: row.id,
        move: moveOf(dragged, row.id, Number.MAX_SAFE_INTEGER),
        gap: row.expanded ? { top: blockBottom(row) + gap, depth: 1 } : null,
      };
    }
    return row.expanded
      ? between(row.id, 0, row.bottom + gap)
      : between(null, indexOf(row) + 1, row.bottom + gap);
  }

  const before = y < (row.top + row.bottom) / 2;
  return between(row.groupId, indexOf(row) + (before ? 0 : 1), before ? row.top : row.bottom + gap);
}

/** Whether `move` puts the dragged row back where it already is. */
function isHome(rows: readonly DropRow[], dragged: DragEntry, move: ListMove): boolean {
  const row = rows.find(
    (candidate) => candidate.isGroup === (dragged.kind === 'group') && candidate.id === dragged.id,
  );
  if (row === undefined) {
    return false;
  }
  const index = rows.filter((candidate) => candidate.groupId === row.groupId).indexOf(row);
  if (move.kind === 'group') {
    return move.placement.to === index;
  }
  return move.placement.groupId === row.groupId && move.placement.index === index;
}

function moveOf(dragged: DragEntry, groupId: string | null, index: number): ListMove {
  if (dragged.kind === 'group') {
    return { kind: 'group', placement: { id: dragged.id, to: index } };
  }
  return { kind: 'item', placement: { id: dragged.id, groupId, index } };
}
