import { ConnectionGroup } from '@connections/ipc/connection-group';

/**
 * Which group sheet the start screen shows: naming a new group (to put `connectionId` in, when it came from a
 * connection's Move to Folder ▸ New Folder…), renaming one, or confirming the deletion of a group with connections.
 */
export type GroupSheet =
  | { kind: 'none' }
  | { kind: 'create'; connectionId: string | null }
  | { kind: 'rename'; group: ConnectionGroup }
  | { kind: 'delete'; group: ConnectionGroup };
