import { EngineKind } from '@core/ipc/common/engine-kind';
import { McpActivityEntry } from '@mcp/ipc/mcp-activity-entry';
import { McpActivityItem } from '@mcp/models/mcp-activity-feed';

/** What each tool does, as the Activity list says it; an unknown tool shows its own name. */
const ACTIONS: Readonly<Record<string, string>> = {
  list_connections: 'Listed the connections',
  list_tables: 'Listed the tables',
  describe_table: 'Described a table',
  run_query: 'Ran a query',
  explain_query: 'Explained a query',
  execute_statement: 'Changed rows',
  propose_changes: 'Proposed changes',
  open_query: 'Opened SQL in the editor',
};

const TIME = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' });
const DATE_TIME = new Intl.DateTimeFormat(undefined, {
  month: 'short',
  day: 'numeric',
  hour: 'numeric',
  minute: '2-digit',
});

/** The list item for `entry`, keyed by `id`; `engines` gives each connection's engine by id. */
export function toMcpActivityItem(
  entry: McpActivityEntry,
  id: number,
  engines: ReadonlyMap<string, EngineKind>,
  now: Date,
): McpActivityItem {
  return {
    key: `${entry.at}-${id}`,
    client: entry.client ?? 'Unknown client',
    tool: entry.tool,
    action: ACTIONS[entry.tool] ?? entry.tool,
    connection: entry.connectionName,
    sql: entry.sql,
    engine: (entry.connectionId && engines.get(entry.connectionId)) || 'postgres',
    result: entry.result,
    outcome: outcomeText(entry),
    time: timeText(new Date(entry.at), now),
  };
}

function outcomeText(entry: McpActivityEntry): string {
  if (entry.result === 'review') {
    return entry.message ?? 'Sent for review';
  }
  if (entry.result !== 'done') {
    return entry.message ?? (entry.result === 'blocked' ? 'Blocked' : 'Failed');
  }
  if (entry.rows === null) {
    return `Done in ${entry.millis} ms`;
  }
  const rows = entry.rows === 1 ? '1 row' : `${entry.rows} rows`;
  // A row change logs the rows it affected, not rows it returned.
  const verb = entry.tool === 'execute_statement' ? ' changed' : '';
  return `${rows}${verb} in ${entry.millis} ms`;
}

/** The time alone for today, with the date otherwise. */
function timeText(at: Date, now: Date): string {
  const today = at.toDateString() === now.toDateString();
  return (today ? TIME : DATE_TIME).format(at);
}
