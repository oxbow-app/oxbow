import { ScriptSummary } from '@core/ipc/common/script-summary';

/**
 * SQL an agent left for the user with `open_query` (Rust `mcp::QueryDraft`). Nothing ran: it opens in a new
 * editor tab, and only the user runs it.
 */
export type QueryDraft = {
  /** Unique while the app runs. */
  readonly id: string;
  /** The client's name (`claude-code`), when it sent one. */
  readonly client: string | null;
  readonly connectionId: string;
  readonly connectionName: string;
  /** The database the agent looked at; the window opens the tab only on the same one. */
  readonly database: string | null;
  /** The agent's name for the tab, if it gave one. */
  readonly title: string | null;
  readonly sql: string;
  readonly summary: ScriptSummary;
};
