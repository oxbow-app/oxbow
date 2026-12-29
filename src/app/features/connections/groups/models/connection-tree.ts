import { ConnectionConfig } from '@connections/ipc/connection-config';
import { ConnectionGroup } from '@connections/ipc/connection-group';

/** A group as the connection list shows it. */
export type ConnectionGroupNode = {
  group: ConnectionGroup;
  /** Its saved connections, in the group's order (only the matching ones while searching). */
  connections: readonly ConnectionConfig[];
  /** Shown open: unfolded by the user, or holding matches of the search. */
  expanded: boolean;
};

/** A top-level item of the connection list: a connection in no group, or a group. `key` tells them apart. */
export type ConnectionTreeItem =
  | { kind: 'connection'; key: string; connection: ConnectionConfig }
  | { kind: 'group'; key: string; node: ConnectionGroupNode };

/** The connection list: its top-level items in the user's order. */
export type ConnectionTree = {
  items: readonly ConnectionTreeItem[];
  /** Whether a search is filtering the list. */
  filtering: boolean;
  /** Every connection shown, in the order of the rows. */
  visible: readonly ConnectionConfig[];
};
