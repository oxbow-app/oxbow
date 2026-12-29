import { TableKind } from '@core/ipc/common/table-kind';

/** The tabs to reopen for a connection, in tab-bar order (Rust `domain::OpenTabs`). */
export type OpenTabs = {
  tabs: OpenTab[];
  /** Position in `tabs` of the selected tab; null when none is selected. */
  active: number | null;
};

/**
 * A tab that was open in a connection's workspace (Rust `domain::OpenTab`): a saved query, a table, a
 * schema's diagram, or a `.sql` file.
 */
export type OpenTab =
  | { kind: 'query'; queryId: string }
  | { kind: 'table'; schema: string | null; table: string; tableKind: TableKind }
  | { kind: 'diagram'; schema: string }
  | { kind: 'file'; path: string };
