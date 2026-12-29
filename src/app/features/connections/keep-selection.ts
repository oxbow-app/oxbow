import { NEW_CONNECTION_ID } from '@connections/new-connection-id';
import { ConnectionConfig } from '@connections/ipc/connection-config';

/** The selection after the list reloads: the same connection if it still exists (or the unsaved new one), else the first one. */
export function keepSelection(
  connections: readonly ConnectionConfig[],
  previous: readonly string[] | undefined,
): string[] {
  const [id] = previous ?? [];
  if (id === NEW_CONNECTION_ID) {
    return [id];
  }
  if (id !== undefined && connections.some((connection) => connection.id === id)) {
    return [id];
  }
  const first = connections[0];
  return first ? [first.id] : [];
}
