import { PendingChange } from '@row-edits/ipc/pending-change';
import { TableRef } from '@core/ipc/common/table-ref';

/**
 * Row changes an agent proposed with `propose_changes` (Rust `mcp::ChangeProposal`). Nothing ran: they become
 * pending grid edits on the table's tab, and only the user's Save applies them.
 */
export type ChangeProposal = {
  /** Unique while the app runs. */
  readonly id: string;
  /** The client's name (`claude-code`), when it sent one. */
  readonly client: string | null;
  readonly connectionId: string;
  readonly connectionName: string;
  /** The database the agent looked at; the window reviews it only on the same one. */
  readonly database: string | null;
  readonly table: TableRef;
  readonly changes: readonly PendingChange[];
  /** An SQL condition on the primary key selecting the rows updates and deletes touch; `null` for inserts only. */
  readonly filter: string | null;
};
