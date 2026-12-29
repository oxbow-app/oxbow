import { ConnectionLayout, LayoutEntry } from '@connections/ipc/connection-layout';

/** The layout (normalized) without group `id`. Its connections stay, at the top level where the group was. */
export function removeGroup(layout: ConnectionLayout, id: string): ConnectionLayout {
  const group = layout.groups.find((candidate) => candidate.id === id);
  if (group === undefined) {
    return layout;
  }
  const freed = group.connectionIds.map((member): LayoutEntry => ({
    kind: 'connection',
    id: member,
  }));
  return {
    order: layout.order.flatMap((entry) =>
      entry.kind === 'group' && entry.id === id ? freed : [entry],
    ),
    groups: layout.groups.filter((candidate) => candidate.id !== id),
  };
}
