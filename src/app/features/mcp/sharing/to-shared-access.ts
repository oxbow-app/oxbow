import { McpConnectionAccess, McpConnectionRow } from '@mcp/ipc/mcp-status';

/**
 * What one "Share with agents" switch turns on, by risk: agents may always see the schema and propose changes for
 * review, since neither changes data; they run queries only on a connection on this computer that is not
 * protected, or once they have a login of their own, because a query reads real rows with that login. The editor
 * stays off: SQL left there runs with the connection's own user once the user runs it.
 */
export function toSharedAccess(row: McpConnectionRow): McpConnectionAccess {
  const safeToQuery = (row.local && !row.protected) || row.mcpUser !== null;
  return {
    schema: true,
    queries: safeToQuery ? 'readOnly' : 'off',
    changes: 'reviewInOxbow',
    editor: false,
  };
}
