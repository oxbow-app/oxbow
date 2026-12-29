import { DropTarget } from '@shared/folder-list/models/drop-target';

/**
 * `target` in a list that sorts itself, for an item now in group `from` (null at the top level): only the group
 * changes, never the place, so no gap opens. Null when the item would stay in its group, and for a dragged group.
 */
export function sortedDrop(target: DropTarget | null, from: string | null): DropTarget | null {
  if (target === null || target.move.kind === 'group') {
    return null;
  }
  const { move } = target;
  const { groupId } = move.placement;
  if (groupId === from) {
    return null;
  }
  return groupId === null
    ? { kind: 'out', move, gap: null }
    : { kind: 'into', groupId, move, gap: null };
}
