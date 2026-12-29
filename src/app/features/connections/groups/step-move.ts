import { LayoutEntry } from '@connections/ipc/connection-layout';
import { ListMove } from '@shared/folder-list/models/list-move';
import { ConnectionTree } from '@connections/groups/models/connection-tree';

/**
 * The move of ⌃⇧↑/↓ and the menus' Move Up and Move Down: the item goes one place up (`step` -1) or down (1)
 * among its siblings, the top-level items (connections and groups alike) or the connections of its group. Null at
 * either end, for an item the tree does not show, and while a search filters the list.
 */
export function stepMove(tree: ConnectionTree, entry: LayoutEntry, step: -1 | 1): ListMove | null {
  if (tree.filtering) {
    return null;
  }
  const topIndex = tree.items.findIndex((item) =>
    item.kind === 'group'
      ? entry.kind === 'group' && item.node.group.id === entry.id
      : entry.kind === 'connection' && item.connection.id === entry.id,
  );
  if (topIndex !== -1) {
    const to = topIndex + step;
    if (to < 0 || to >= tree.items.length) {
      return null;
    }
    return entry.kind === 'group'
      ? { kind: 'group', placement: { id: entry.id, to } }
      : { kind: 'item', placement: { id: entry.id, groupId: null, index: to } };
  }
  if (entry.kind === 'group') {
    return null;
  }
  for (const item of tree.items) {
    if (item.kind !== 'group') {
      continue;
    }
    const index = item.node.connections.findIndex((connection) => connection.id === entry.id);
    if (index === -1) {
      continue;
    }
    const to = index + step;
    if (to < 0 || to >= item.node.connections.length) {
      return null;
    }
    return {
      kind: 'item',
      placement: { id: entry.id, groupId: item.node.group.id, index: to },
    };
  }
  return null;
}
