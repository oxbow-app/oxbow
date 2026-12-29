import { McpConnectionRow } from '@mcp/ipc/mcp-status';
import { toSharedAccess } from '@mcp/sharing/to-shared-access';

describe('toSharedAccess', () => {
  const row: McpConnectionRow = {
    id: 'c1',
    name: 'Bookshop',
    engine: 'postgres',
    local: true,
    access: { schema: false, queries: 'off', changes: 'off', editor: false },
    mcpUser: null,
    hidden: { tables: [], columns: [] },
    protected: false,
  };

  it('lets agents read and propose on a connection on this computer', () => {
    expect(toSharedAccess(row)).toEqual({
      schema: true,
      queries: 'readOnly',
      changes: 'reviewInOxbow',
      editor: false,
    });
  });

  it('keeps queries off on a remote or protected connection without a login of its own', () => {
    expect(toSharedAccess({ ...row, local: false }).queries).toBe('off');
    expect(toSharedAccess({ ...row, protected: true }).queries).toBe('off');
    expect(toSharedAccess({ ...row, protected: true }).changes).toBe('reviewInOxbow');
  });

  it('lets agents read once they log in as a user of their own', () => {
    expect(toSharedAccess({ ...row, local: false, mcpUser: 'oxbow_agent' }).queries).toBe(
      'readOnly',
    );
  });

  it('never turns on writes', () => {
    expect(
      toSharedAccess({ ...row, access: { ...row.access, queries: 'readWrite' } }).queries,
    ).toBe('readOnly');
  });
});
