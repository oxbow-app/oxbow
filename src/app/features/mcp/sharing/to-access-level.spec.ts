import { McpConnectionRow } from '@mcp/ipc/mcp-status';
import { toAccessLevel, withAccessLevel } from './to-access-level';

const row = (overrides: Partial<McpConnectionRow> = {}): McpConnectionRow => ({
  id: 'c1',
  name: 'Bookshop',
  engine: 'postgres',
  local: true,
  access: { schema: true, queries: 'readOnly', changes: 'reviewInOxbow', editor: true },
  mcpUser: null,
  hidden: { tables: [], columns: [] },
  protected: false,
  ...overrides,
});

const notShared = { schema: false, queries: 'off', changes: 'off', editor: false } as const;

describe('toAccessLevel', () => {
  it('reads the level from the schema and the queries', () => {
    expect(toAccessLevel(row({ access: notShared }))).toBe('notShared');
    expect(toAccessLevel(row({ access: { ...row().access, queries: 'off' } }))).toBe('schemaOnly');
    expect(toAccessLevel(row())).toBe('readOnly');
    expect(toAccessLevel(row({ access: { ...row().access, queries: 'readWrite' } }))).toBe(
      'readWrite',
    );
  });
});

describe('withAccessLevel', () => {
  it('turns everything off when the connection stops being shared', () => {
    expect(withAccessLevel(row(), 'notShared')).toEqual(notShared);
  });

  it('keeps proposed changes and the editor when moving between shared levels', () => {
    expect(withAccessLevel(row(), 'readWrite')).toEqual({
      schema: true,
      queries: 'readWrite',
      changes: 'reviewInOxbow',
      editor: true,
    });
    expect(withAccessLevel(row(), 'schemaOnly').queries).toBe('off');
  });

  it('starts a newly shared connection from what is safe for it', () => {
    expect(withAccessLevel(row({ access: notShared }), 'readOnly')).toEqual({
      schema: true,
      queries: 'readOnly',
      changes: 'reviewInOxbow',
      editor: false,
    });
  });
});
