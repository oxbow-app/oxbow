import { buildItems } from '@open-anything/build-items';
import { RoutineInfo } from '@schema/ipc/schema-objects';

const routine: RoutineInfo = {
  name: 'total_due',
  kind: 'function',
  arguments: 'customer integer',
  signature: 'total_due(integer)',
  returnType: 'numeric',
  language: 'sql',
};

describe('buildItems', () => {
  it('lists open tabs, saved queries, tables and routines, each once', () => {
    const items = buildItems({
      tabs: [
        {
          kind: 'table',
          id: 'table:public.orders',
          title: 'orders',
          table: { schema: 'public', table: 'orders' },
          tableKind: 'table',
        },
        { kind: 'query', id: 'query:q1', title: 'Report', queryId: 'q1' },
      ],
      queries: [
        { id: 'q1', connectionId: 'c', name: 'Report', sql: '', updatedAtMs: 0, folderId: null },
        { id: 'q2', connectionId: 'c', name: 'Cleanup', sql: '', updatedAtMs: 0, folderId: null },
      ],
      tree: {
        schemas: [
          {
            name: 'public',
            tables: [
              { name: 'orders', kind: 'table' },
              { name: 'active_users', kind: 'view' },
            ],
          },
        ],
      },
      routines: new Map([['public', [routine]]]),
    });

    expect(items.map((item) => [item.kind, item.name, item.detail])).toEqual([
      ['tab', 'orders', 'Open Tab'],
      ['tab', 'Report', 'Open Tab'],
      ['query', 'Cleanup', 'Saved Query'],
      ['table', 'active_users', 'View'],
      ['routine', 'total_due', 'Function'],
    ]);
  });

  it('names the schema when the connection has several', () => {
    const items = buildItems({
      tabs: [],
      queries: [],
      tree: {
        schemas: [
          { name: 'public', tables: [{ name: 'orders', kind: 'table' }] },
          { name: 'sales', tables: [{ name: 'orders', kind: 'table' }] },
        ],
      },
      routines: new Map(),
    });

    expect(items.map((item) => item.detail)).toEqual(['Table · public', 'Table · sales']);
  });
});
