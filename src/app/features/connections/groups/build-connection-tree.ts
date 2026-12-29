import { ConnectionConfig } from '@connections/ipc/connection-config';
import { ConnectionLayout } from '@connections/ipc/connection-layout';
import { ConnectionTree, ConnectionTreeItem } from '@connections/groups/models/connection-tree';
import { normalizeLayout } from '@connections/groups/normalize-layout';
import { matchesConnection } from '@connections/search/matches-connection';
import { searchTerms } from '@connections/search/search-terms';

/**
 * The connection list for `query`: the top-level items (connections in no group, and groups with their
 * connections) in the order of the layout, made whole by `normalizeLayout`. While searching, only matches show,
 * every group with a match is open, and groups without one hide.
 */
export function buildConnectionTree(
  connections: readonly ConnectionConfig[],
  layout: ConnectionLayout,
  query: string,
): ConnectionTree {
  const terms = searchTerms(query);
  const filtering = terms.length > 0;
  const shown = (connection: ConnectionConfig): boolean =>
    !filtering || matchesConnection(connection, terms);

  const byId = new Map(connections.map((connection) => [connection.id, connection]));
  const { order, groups } = normalizeLayout(connections, layout);
  const groupsById = new Map(groups.map((group) => [group.id, group]));

  const items = order.flatMap((entry): ConnectionTreeItem[] => {
    const key = `${entry.kind}:${entry.id}`;
    if (entry.kind === 'connection') {
      const connection = byId.get(entry.id);
      return connection !== undefined && shown(connection)
        ? [{ kind: 'connection', key, connection }]
        : [];
    }
    const group = groupsById.get(entry.id);
    if (group === undefined) {
      return [];
    }
    const members = group.connectionIds
      .map((id) => byId.get(id))
      .filter((connection) => connection !== undefined)
      .filter(shown);
    if (filtering && members.length === 0) {
      return [];
    }
    return [
      {
        kind: 'group',
        key,
        node: { group, connections: members, expanded: filtering || !group.collapsed },
      },
    ];
  });

  return {
    items,
    filtering,
    visible: items.flatMap((item) => {
      if (item.kind === 'connection') {
        return [item.connection];
      }
      return item.node.expanded ? item.node.connections : [];
    }),
  };
}
