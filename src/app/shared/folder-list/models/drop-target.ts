import { ListMove } from '@shared/folder-list/models/list-move';

/**
 * A draggable row of the list: a group's header (`isGroup`) or an item. `groupId` is the group
 * the row sits in (null at the top level, and always for a header); `expanded` says whether a header's group is
 * open. A flag rather than a kind, so a template can write the row's data as a plain object literal.
 */
export type DragRow = {
  id: string;
  isGroup: boolean;
  groupId: string | null;
  expanded: boolean;
};

/**
 * A row and where it is laid out: its top and bottom edges in the same coordinates as the pointer, without any
 * shift the drag preview gives it.
 */
export type DropRow = DragRow & { top: number; bottom: number };

/**
 * The empty slot that opens where the dragged row would land: its top, measured in the list as it would be with
 * the dragged row taken out, and its level (0 at the top level, 1 inside a group).
 */
export type DropGap = { top: number; depth: 0 | 1 };

/**
 * Where a dragged row would land: into a group (its whole header lights up, and an open group also opens a gap
 * after its last row), or between rows, where a gap opens. In a list that sorts itself no gap opens: the item goes
 * into a group or `out` of its own.
 */
export type DropTarget =
  | { kind: 'into'; groupId: string; move: ListMove; gap: DropGap | null }
  | { kind: 'between'; move: ListMove; gap: DropGap }
  | { kind: 'out'; move: ListMove; gap: null };
