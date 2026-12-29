import { McpConnectionRow } from '@mcp/ipc/mcp-status';

const QUERIES = { off: 'Schema Only', readOnly: 'Read Only', readWrite: 'Read & Write' } as const;

/**
 * A connection's access in a few words, for the Agents sidebar beside its name: "Not shared", "Protected", or its
 * queries level ("Read Only").
 */
export function toSharingLevel(row: McpConnectionRow): string {
  if (!row.access.schema) {
    return 'Not shared';
  }
  return row.protected ? 'Protected' : QUERIES[row.access.queries];
}
