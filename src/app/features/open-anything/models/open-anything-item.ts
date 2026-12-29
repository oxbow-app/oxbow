import { TableKind } from '@core/ipc/common/table-kind';
import { RoutineInfo } from '@schema/ipc/schema-objects';
import { SavedQuery } from '@queries/ipc/saved-query';
import { WorkspaceTab } from '@tabs/models/workspace-tab';

/** Something Open Anything lists: what it is, the name it is found by and where it lives. */
export type OpenAnythingItem = TableItem | RoutineItem | QueryItem | TabItem;

type ItemBase = {
  /** Unique in the list. */
  id: string;
  /** What the search matches. */
  name: string;
  /** Shown faint after the name: the schema, or what kind of tab. */
  detail: string;
};

/** A table or view of the connection. */
export type TableItem = ItemBase & { kind: 'table'; schema: string; tableKind: TableKind };

/** A function or procedure of the connection; choosing it shows its definition. */
export type RoutineItem = ItemBase & { kind: 'routine'; schema: string; routine: RoutineInfo };

/** A saved query of the connection. */
export type QueryItem = ItemBase & { kind: 'query'; query: SavedQuery };

/** A tab open in the window. */
export type TabItem = ItemBase & { kind: 'tab'; tab: WorkspaceTab };
