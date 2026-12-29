import { ConnectionLayout, LayoutEntry } from '@connections/ipc/connection-layout';

/**
 * The layout (normalized) after putting connection `id` in group `groupId` at `index`, or at the top level at
 * `index` when `groupId` is null. Indexes are clamped and count the items without the connection. It leaves the
 * place it was in. Returns new arrays and objects, never the ones given.
 */
export function placeConnection(
  layout: ConnectionLayout,
  id: string,
  groupId: string | null,
  index: number,
): ConnectionLayout {
  const insert = <T>(items: readonly T[], item: T): T[] => {
    const at = Math.max(0, Math.min(index, items.length));
    return [...items.slice(0, at), item, ...items.slice(at)];
  };
  const groups = layout.groups.map((group) => {
    const others = group.connectionIds.filter((member) => member !== id);
    if (group.id === groupId) {
      return { ...group, connectionIds: insert(others, id) };
    }
    return others.length === group.connectionIds.length
      ? group
      : { ...group, connectionIds: others };
  });
  const entry: LayoutEntry = { kind: 'connection', id };
  const order = layout.order.filter((other) => other.kind !== 'connection' || other.id !== id);
  return { order: groupId === null ? insert(order, entry) : order, groups };
}
