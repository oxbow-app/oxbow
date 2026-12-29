import { McpConnectionRow } from '@mcp/ipc/mcp-status';
import { toSharingLevel } from './to-sharing-level';

const row = (overrides: Partial<McpConnectionRow> = {}): McpConnectionRow => ({
  id: 'c1',
  name: 'Bookshop',
  engine: 'postgres',
  local: true,
  access: { schema: true, queries: 'readOnly', changes: 'off', editor: false },
  mcpUser: null,
  hidden: { tables: [], columns: [] },
  protected: false,
  ...overrides,
});

describe('toSharingLevel', () => {
  it('says a connection agents cannot see is not shared', () => {
    expect(
      toSharingLevel(
        row({ access: { schema: false, queries: 'off', changes: 'off', editor: false } }),
      ),
    ).toBe('Not shared');
  });

  it('names the queries level of a shared connection', () => {
    expect(toSharingLevel(row())).toBe('Read Only');
    expect(
      toSharingLevel(
        row({ access: { schema: true, queries: 'off', changes: 'off', editor: false } }),
      ),
    ).toBe('Schema Only');
  });

  it('puts protection before the level', () => {
    expect(toSharingLevel(row({ protected: true }))).toBe('Protected');
  });
});
