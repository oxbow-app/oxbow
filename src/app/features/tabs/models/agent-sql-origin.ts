import { ScriptSummary } from '@core/ipc/common/script-summary';

/** Where a query tab's SQL came from when an agent left it there (`open_query`). */
export type AgentSqlOrigin = {
  /** The client's name (`claude-code`), when it sent one. */
  readonly client: string | null;
  /** The agent's name for the tab; the query is saved under it, or as "Untitled Query N" without one. */
  readonly title: string | null;
  readonly summary: ScriptSummary;
  /** The SQL as the agent sent it; the tab is saved as a query once its script differs. */
  readonly sql: string;
};
