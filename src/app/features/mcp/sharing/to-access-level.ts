import { McpConnectionAccess, McpConnectionRow } from '@mcp/ipc/mcp-status';
import { toSharedAccess } from '@mcp/sharing/to-shared-access';

/**
 * How far agents get on a connection, as Settings › Agents offers it in one segmented control: whether they see
 * it at all, and then what their queries may do. Proposed changes, the editor and protection are set apart.
 */
export type AccessLevel = 'notShared' | 'schemaOnly' | 'readOnly' | 'readWrite';

/** A connection's level, from what it shares. */
export function toAccessLevel(row: McpConnectionRow): AccessLevel {
  if (!row.access.schema) {
    return 'notShared';
  }
  switch (row.access.queries) {
    case 'off':
      return 'schemaOnly';
    case 'readOnly':
      return 'readOnly';
    case 'readWrite':
      return 'readWrite';
  }
}

/**
 * What a connection shares at `level`. Sharing one that was not shared starts from what is safe for it
 * (`toSharedAccess`: changes go to review, the editor stays off); moving between shared levels keeps those.
 */
export function withAccessLevel(row: McpConnectionRow, level: AccessLevel): McpConnectionAccess {
  if (level === 'notShared') {
    return { schema: false, queries: 'off', changes: 'off', editor: false };
  }
  const base = row.access.schema ? row.access : toSharedAccess(row);
  const queries = level === 'schemaOnly' ? 'off' : level;
  return { ...base, schema: true, queries };
}
