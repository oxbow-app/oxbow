import { ConnectionGroup } from '@connections/ipc/connection-group';
import { ConnectionLayout, LayoutEntry } from '@connections/ipc/connection-layout';
import { placeConnection } from '@connections/groups/place-connection';

/**
 * The layout (normalized) with `group` added. Made from a connection (`connectionId`), the group holds it and
 * takes its place when it was at the top level, so the group shows where the user was looking; otherwise it goes
 * at the end.
 */
export function addGroup(
  layout: ConnectionLayout,
  group: ConnectionGroup,
  connectionId: string | null,
): ConnectionLayout {
  const entry: LayoutEntry = { kind: 'group', id: group.id };
  const at = layout.order.findIndex(
    (other) => other.kind === 'connection' && other.id === connectionId,
  );
  const order =
    at === -1
      ? [...layout.order, entry]
      : [...layout.order.slice(0, at), entry, ...layout.order.slice(at)];
  const added = { order, groups: [...layout.groups, group] };
  return connectionId === null ? added : placeConnection(added, connectionId, group.id, 0);
}
