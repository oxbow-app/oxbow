import { ConnectionLayout } from '@connections/ipc/connection-layout';
import { moveItem } from '@connections/groups/move-item';

/** The layout (normalized) after moving group `id` to index `to` of the top level. Indexes off it change nothing. */
export function moveGroup(layout: ConnectionLayout, id: string, to: number): ConnectionLayout {
  const from = layout.order.findIndex((entry) => entry.kind === 'group' && entry.id === id);
  return { ...layout, order: moveItem(layout.order, from, to) };
}
