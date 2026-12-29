import { ConnectionConfig } from '@connections/ipc/connection-config';
import { ConnectionLayout } from '@connections/ipc/connection-layout';
import { buildConnectionTree } from '@connections/groups/build-connection-tree';
import { NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { ServerPage } from '@tabs/models/workspace-tab';

/** What the connection menu of the sidebar header can do. */
export type ConnectionMenuActions = {
  switchTo: (connection: ConnectionConfig) => void;
  backUp: () => void;
  restore: () => void;
  /** Opens the Search Data tab. */
  searchData: () => void;
  manage: () => void;
  disconnect: () => void;
  /** Opens the Processes or Users tab; absent when the engine has no server to administer. */
  openServer?: (page: ServerPage) => void;
};

/**
 * The native menu of the sidebar header's connection name: the saved connections as the start screen lists them
 * (in its order, each group with connections as a submenu; the current one marked with a check and doing
 * nothing), then Back Up… and Restore… for the current connection, then Search Data… with Processes and Users when the
 * server has them, then Manage Connections… and Disconnect.
 */
export function connectionMenuItems(
  connections: readonly ConnectionConfig[],
  layout: ConnectionLayout,
  currentId: string | null,
  actions: ConnectionMenuActions,
): NativeMenuItem[] {
  const item = (connection: ConnectionConfig): NativeMenuItem =>
    connection.id === currentId
      ? { kind: 'item', text: `✓ ${connection.name}`, choose: () => undefined }
      : { kind: 'item', text: connection.name, choose: () => actions.switchTo(connection) };
  const saved = buildConnectionTree(connections, layout, '').items.flatMap(
    (entry): NativeMenuItem[] => {
      if (entry.kind === 'connection') {
        return [item(entry.connection)];
      }
      const { group, connections: members } = entry.node;
      return members.length === 0
        ? []
        : [{ kind: 'submenu', text: group.name, items: members.map(item) }];
    },
  );
  const openServer = actions.openServer;
  const server: NativeMenuItem[] = openServer
    ? [
        { kind: 'item', text: 'Processes', choose: () => openServer('processes') },
        { kind: 'item', text: 'Users', choose: () => openServer('users') },
      ]
    : [];
  return [
    ...saved,
    ...(saved.length > 0 ? [{ kind: 'separator' } as const] : []),
    { kind: 'item', text: 'Back Up…', choose: actions.backUp },
    { kind: 'item', text: 'Restore…', choose: actions.restore },
    { kind: 'separator' },
    { kind: 'item', text: 'Search Data…', choose: actions.searchData },
    ...server,
    { kind: 'separator' },
    { kind: 'item', text: 'Manage Connections…', choose: actions.manage },
    { kind: 'item', text: 'Disconnect', choose: actions.disconnect },
  ];
}
