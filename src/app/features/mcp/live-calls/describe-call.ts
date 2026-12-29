import { McpCallStarted } from '@mcp/ipc/mcp-call-event';
import { agentName } from '@shared/agents/agent-name';

/** What each tool is doing while it runs; an unknown tool shows its own name. */
const RUNNING: Readonly<Record<string, string>> = {
  list_connections: 'listing the connections',
  list_tables: 'listing the tables',
  describe_table: 'describing a table',
  run_query: 'running a query',
  explain_query: 'explaining a query',
  execute_statement: 'changing rows',
  propose_changes: 'proposing changes',
  open_query: 'opening SQL in the editor',
};

/** The tools that run a statement on the server, which Cancel can stop. */
const CANCELLABLE = new Set(['run_query', 'explain_query', 'execute_statement']);

/** "Claude Code is running a query on Bookshop", and whether Cancel can stop it. */
export function describeCall(call: McpCallStarted): { text: string; cancellable: boolean } {
  const doing = RUNNING[call.tool] ?? call.tool;
  const on = call.connection ? ` on ${call.connection}` : '';
  return {
    text: `${agentName(call.client)} is ${doing}${on}`,
    cancellable: CANCELLABLE.has(call.tool),
  };
}
