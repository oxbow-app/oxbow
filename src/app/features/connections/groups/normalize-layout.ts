import { ConnectionConfig } from '@connections/ipc/connection-config';
import { ConnectionLayout, LayoutEntry } from '@connections/ipc/connection-layout';

/**
 * The layout as the list shows it, with every saved connection exactly once. A group keeps only the ids of saved
 * connections, and a connection named by two groups stays in the first. The order keeps the connections in no
 * group and the groups it names, once each, and then adds what it misses: the connections in no group (in their
 * saved order), then the groups. So a file saved before the free order lists its groups after the connections
 * in none.
 */
export function normalizeLayout(
  connections: readonly ConnectionConfig[],
  layout: ConnectionLayout,
): ConnectionLayout {
  const saved = new Set(connections.map((connection) => connection.id));
  const claimed = new Set<string>();
  const groups = layout.groups.map((group) => {
    const own = group.connectionIds.filter((id) => saved.has(id) && !claimed.has(id));
    own.forEach((id) => claimed.add(id));
    return own.length === group.connectionIds.length ? group : { ...group, connectionIds: own };
  });

  const candidates: LayoutEntry[] = [
    ...connections
      .filter((connection) => !claimed.has(connection.id))
      .map((connection): LayoutEntry => ({ kind: 'connection', id: connection.id })),
    ...groups.map((group): LayoutEntry => ({ kind: 'group', id: group.id })),
  ];
  const key = (entry: LayoutEntry): string => `${entry.kind}:${entry.id}`;
  const valid = new Set(candidates.map(key));
  const listed = new Set<string>();
  const kept = layout.order.filter((entry) => {
    const entryKey = key(entry);
    if (!valid.has(entryKey) || listed.has(entryKey)) {
      return false;
    }
    listed.add(entryKey);
    return true;
  });
  const missing = candidates.filter((entry) => !listed.has(key(entry)));
  return { order: [...kept, ...missing], groups };
}
