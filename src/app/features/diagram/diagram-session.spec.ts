import { SchemaChange } from '@diagram/ipc/schema-change';
import { DiagramLayout, TablePosition } from '@diagram/ipc/diagram-layout';
import { DiagramTable, SchemaDiagram } from '@diagram/ipc/schema-diagram';
import { StructureColumn } from '@structure/ipc/table-structure';
import { DiagramSession } from '@diagram/diagram-session';
import { cardHeight } from '@diagram/geometry/card-height';

const column = (name: string, isPrimaryKey = false): StructureColumn => ({
  name,
  dataType: 'integer',
  nullable: !isPrimaryKey,
  default: null,
  comment: null,
  identity: null,
  generated: null,
  onUpdate: null,
  collation: null,
  isPrimaryKey,
});

const table = (name: string, columns: StructureColumn[]): DiagramTable => ({
  name,
  kind: 'table',
  comment: null,
  columns,
  primaryKey: {
    name: `${name}_pkey`,
    columns: columns.filter((c) => c.isPrimaryKey).map((c) => c.name),
  },
  indexes: [],
});

const DIAGRAM: SchemaDiagram = {
  schema: 'public',
  tables: [
    table('orders', [column('id', true), column('user_id'), column('total')]),
    table('users', [column('id', true), column('name')]),
  ],
  foreignKeys: [
    {
      name: 'orders_user_fkey',
      schema: 'public',
      table: 'orders',
      columns: ['user_id'],
      referencedSchema: 'public',
      referencedTable: 'users',
      referencedColumns: ['id'],
      onUpdate: 'noAction',
      onDelete: 'cascade',
    },
    {
      name: 'orders_audit_fkey',
      schema: 'public',
      table: 'orders',
      columns: ['total'],
      referencedSchema: 'audit',
      referencedTable: 'log',
      referencedColumns: ['id'],
      onUpdate: 'noAction',
      onDelete: 'noAction',
    },
  ],
};

describe('DiagramSession', () => {
  let saved: DiagramLayout;
  let writes: DiagramLayout[];
  let layouts: number;
  /** What the database holds: `loadDiagram` answers with it, and a test changes it as an apply would. */
  let database: SchemaDiagram;
  let applied: (readonly SchemaChange[])[];
  let applyChanges: (changes: readonly SchemaChange[]) => Promise<void>;
  let schemaChanges: number;
  let readOnly: boolean;

  const session = (diagram: SchemaDiagram = DIAGRAM) => {
    database = diagram;
    return new DiagramSession('public', {
      loadDiagram: () => Promise.resolve(database),
      loadLayout: () => Promise.resolve(saved),
      saveLayout: (_connection, _schema, layout) => {
        writes.push(layout);
        return Promise.resolve();
      },
      previewChanges: (_session, schema, changes) =>
        Promise.resolve(
          changes.map((change, index) => ({
            change: index,
            lastChange: index,
            sql: `-- ${schema}`,
          })),
        ),
      applyChanges: (_session, _schema, changes) => {
        applied.push(changes);
        return applyChanges(changes);
      },
      schemaChanged: () => void schemaChanges++,
      sessionId: () => 'session-1',
      connectionId: () => 'c1',
      readOnly: () => readOnly,
      layout: async (cards) => {
        layouts++;
        return Object.fromEntries(
          cards.map((card, index): [string, TablePosition] => [
            card.name,
            { x: index * 300, y: 0 },
          ]),
        );
      },
    });
  };

  beforeEach(() => {
    saved = { positions: {} };
    writes = [];
    layouts = 0;
    applied = [];
    applyChanges = () => Promise.resolve();
    schemaChanges = 0;
    readOnly = false;
    vi.useFakeTimers();
  });

  afterEach(() => vi.useRealTimers());

  it('lays every table out the first time and saves the positions', async () => {
    const diagram = session();
    await diagram.load();

    expect(diagram.status()).toEqual({ kind: 'loaded' });
    expect(layouts).toBe(1);
    expect(diagram.positions()).toEqual({ orders: { x: 0, y: 0 }, users: { x: 300, y: 0 } });
    await vi.advanceTimersByTimeAsync(500);
    expect(writes).toEqual([{ positions: diagram.positions() }]);
  });

  it('keeps saved positions and places only new tables, without the layout', async () => {
    saved = { positions: { orders: { x: 40, y: 60 } } };
    const diagram = session();
    await diagram.load();

    expect(layouts).toBe(0);
    expect(diagram.positions()['orders']).toEqual({ x: 40, y: 60 });
    expect(diagram.positions()['users']).toBeDefined();
  });

  it('draws the foreign keys within the schema from column row to column row', async () => {
    const diagram = session();
    await diagram.load();

    expect(
      diagram
        .edges()
        .map(({ fromTable, fromColumn, toTable, toColumn }) => [
          fromTable,
          fromColumn,
          toTable,
          toColumn,
        ]),
    ).toEqual([['orders', 1, 'users', 0]]);
    expect(diagram.boxes().find((box) => box.name === 'orders')?.height).toBe(cardHeight(3));
  });

  it('keeps the boxes and lines a move does not touch, and routes again only the moved lines', async () => {
    saved = {
      positions: { orders: { x: 0, y: 0 }, users: { x: 300, y: 0 }, notes: { x: 0, y: 300 } },
    };
    const diagram = session({
      ...DIAGRAM,
      tables: [...DIAGRAM.tables, table('notes', [column('id', true)])],
    });
    await diagram.load();
    const boxOf = (name: string) => diagram.boxes().find((box) => box.name === name);
    const users = boxOf('users');
    const line = diagram.edges()[0];

    diagram.move('notes', { x: 40, y: 300 });
    expect(boxOf('users')).toBe(users);
    expect(diagram.edges()[0]).toBe(line);

    diagram.move('orders', { x: 0, y: 40 });
    expect(boxOf('users')).toBe(users);
    expect(diagram.edges()[0].path).not.toBe(line.path);
  });

  it('shows only key columns in Keys Only, foreign key columns included', async () => {
    const diagram = session();
    await diagram.load();

    diagram.keysOnly.set(true);

    expect(
      diagram
        .visibleColumns()
        .get('orders')
        ?.map((c) => c.name),
      // `total` is the column of the foreign key to another schema.
    ).toEqual(['id', 'user_id', 'total']);
    expect(
      diagram
        .visibleColumns()
        .get('users')
        ?.map((c) => c.name),
    ).toEqual(['id']);
  });

  it('saves a move once, a moment after the last one', async () => {
    saved = { positions: { orders: { x: 0, y: 0 }, users: { x: 300, y: 0 } } };
    const diagram = session();
    await diagram.load();

    diagram.move('orders', { x: 10.4, y: 20.6 });
    diagram.move('orders', { x: 12, y: 22 });
    await vi.advanceTimersByTimeAsync(499);
    expect(writes).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);

    expect(writes).toEqual([{ positions: { orders: { x: 12, y: 22 }, users: { x: 300, y: 0 } } }]);
  });

  it('writes a move still waiting for its timer when flushed, and only once', async () => {
    saved = { positions: { orders: { x: 0, y: 0 }, users: { x: 300, y: 0 } } };
    const diagram = session();
    await diagram.load();

    diagram.move('orders', { x: 12, y: 22 });
    await diagram.flush();
    expect(writes).toEqual([{ positions: { orders: { x: 12, y: 22 }, users: { x: 300, y: 0 } } }]);

    await vi.advanceTimersByTimeAsync(500);
    await diagram.flush();
    expect(writes).toHaveLength(1);
  });

  it('highlights the tables whose name contains the filter', async () => {
    const diagram = session();
    await diagram.load();

    diagram.filter.set(' USE ');

    expect([...diagram.matches()]).toEqual(['users']);
  });

  it('fits the diagram when the canvas measured before the load', async () => {
    const diagram = session();
    diagram.setCanvasSize(800, 600);
    await diagram.load();

    expect(diagram.viewport()).not.toEqual({ x: 0, y: 0, zoom: 1 });
  });

  it('fits the diagram when the canvas measures after the load', async () => {
    const diagram = session();
    await diagram.load();
    expect(diagram.viewport()).toEqual({ x: 0, y: 0, zoom: 1 });

    diagram.setCanvasSize(800, 600);

    expect(diagram.viewport()).not.toEqual({ x: 0, y: 0, zoom: 1 });
  });

  it('fits the diagram once the canvas gets a height', async () => {
    const diagram = session();
    diagram.setCanvasSize(800, 0);
    await diagram.load();

    diagram.setCanvasSize(800, 600);

    expect(diagram.viewport()).not.toEqual({ x: 0, y: 0, zoom: 1 });
  });

  it('says why the diagram could not load', async () => {
    const diagram = new DiagramSession('public', {
      loadDiagram: () => Promise.reject({ kind: 'connectionLost', message: 'gone' }),
      loadLayout: () => Promise.resolve({ positions: {} }),
      saveLayout: () => Promise.resolve(),
      previewChanges: () => Promise.resolve([]),
      applyChanges: () => Promise.resolve(),
      schemaChanged: () => undefined,
      sessionId: () => 'session-1',
      connectionId: () => 'c1',
      readOnly: () => false,
      layout: () => Promise.resolve({}),
    });

    await diagram.load();

    expect(diagram.status()).toMatchObject({ kind: 'failed', error: { kind: 'connectionLost' } });
  });

  describe('pending schema changes', () => {
    const addNote: SchemaChange = {
      kind: 'addColumn',
      table: 'users',
      column: {
        name: 'note',
        dataType: 'text',
        nullable: true,
        default: null,
        autoIncrement: false,
        onUpdate: null,
        collation: null,
        comment: null,
      },
    };
    const renameUsers: SchemaChange = { kind: 'renameTable', table: 'users', newName: 'people' };
    const dropOrders: SchemaChange = { kind: 'dropTable', table: 'orders' };

    /** `DIAGRAM` as the database has it once `users` got the `note` column. */
    const withNote = (): SchemaDiagram => ({
      ...DIAGRAM,
      tables: DIAGRAM.tables.map((table) =>
        table.name === 'users' ? { ...table, columns: [...table.columns, column('note')] } : table,
      ),
    });

    it('shows the loaded diagram with the pending changes laid over it', async () => {
      const diagram = session();
      await diagram.load();

      diagram.change(addNote);
      diagram.change(dropOrders);

      expect(diagram.pending()).toEqual([addNote, dropOrders]);
      expect(diagram.view()?.columns.get('users')?.get('note')).toBe('added');
      expect(diagram.view()?.tables.get('orders')).toBe('dropped');
      expect(diagram.edges()[0].mark).toBe('dropped');
    });

    it('keeps no change on a read-only connection', async () => {
      readOnly = true;
      const diagram = session();
      await diagram.load();

      diagram.change(addNote);

      expect(diagram.editable()).toBe(false);
      expect(diagram.pending()).toEqual([]);
    });

    it('takes the last change back on undo, and every change on discard', async () => {
      const diagram = session();
      await diagram.load();
      diagram.change(addNote);
      diagram.change(dropOrders);

      diagram.undo();
      expect(diagram.pending()).toEqual([addNote]);

      diagram.discard();
      expect(diagram.pending()).toEqual([]);
      expect(diagram.diagram()).toEqual(DIAGRAM);
    });

    it('undoes a change folded into an earlier one back to the list before it', async () => {
      const diagram = session();
      await diagram.load();
      diagram.change(addNote);
      diagram.change({ kind: 'renameColumn', table: 'users', column: 'note', newName: 'memo' });

      expect(diagram.pending()).toEqual([
        { ...addNote, column: { ...addNote.column, name: 'memo' } },
      ]);
      diagram.undo();
      expect(diagram.pending()).toEqual([addNote]);
      diagram.undo();
      expect(diagram.pending()).toEqual([]);
      expect(diagram.canUndo()).toBe(false);
    });

    it('takes several changes as one edit, undone together', async () => {
      const diagram = session();
      await diagram.load();

      diagram.change(addNote, dropOrders);
      expect(diagram.pending()).toEqual([addNote, dropOrders]);
      diagram.undo();
      expect(diagram.pending()).toEqual([]);
    });

    it('takes no change while the changes are being applied', async () => {
      const diagram = session();
      await diagram.load();
      diagram.change(addNote);
      let finish = () => undefined as void;
      applyChanges = () => new Promise<void>((resolve) => (finish = resolve));

      const applying = diagram.apply();
      diagram.change(dropOrders);
      diagram.undo();
      diagram.discard();

      expect(diagram.pending()).toEqual([addNote]);
      finish();
      await applying;
    });

    it('keeps a renamed card in place, and saves its position under the loaded name', async () => {
      saved = { positions: { orders: { x: 0, y: 0 }, users: { x: 400, y: 80 } } };
      const diagram = session();
      await diagram.load();

      diagram.change(renameUsers);
      diagram.move('people', { x: 500, y: 90 });

      expect(diagram.boxes().find((box) => box.name === 'people')).toMatchObject({ x: 500, y: 90 });
      expect(diagram.positions()['users']).toEqual({ x: 500, y: 90 });
      expect(diagram.positions()['people']).toBeUndefined();
    });

    it('places a new table under the others', async () => {
      saved = { positions: { orders: { x: 0, y: 0 }, users: { x: 400, y: 0 } } };
      const diagram = session();
      await diagram.load();

      diagram.change({
        kind: 'createTable',
        table: 'tags',
        columns: [{ ...addNote.column, name: 'id' }],
        primaryKey: ['id'],
      });

      expect(diagram.positions()['tags']?.y).toBeGreaterThan(0);
      expect(diagram.boxes().map((box) => box.name)).toContain('tags');
    });

    it('previews the DDL of the pending changes', async () => {
      const diagram = session();
      await diagram.load();
      diagram.change(addNote);

      expect(await diagram.preview()).toEqual([{ change: 0, lastChange: 0, sql: '-- public' }]);
    });

    it('applies the changes, loads the schema again and tells the workspace', async () => {
      const diagram = session();
      await diagram.load();
      diagram.change(addNote);
      applyChanges = () => {
        database = withNote();
        return Promise.resolve();
      };

      await diagram.apply();

      expect(applied).toEqual([[addNote]]);
      expect(diagram.pending()).toEqual([]);
      expect(diagram.applying()).toEqual({ kind: 'idle' });
      expect(diagram.tables()[1].columns.map((c) => c.name)).toEqual(['id', 'name', 'note']);
      expect(schemaChanges).toBe(1);
    });

    it('keeps a renamed card in place once the rename is applied', async () => {
      saved = { positions: { orders: { x: 0, y: 0 }, users: { x: 400, y: 80 } } };
      const diagram = session();
      await diagram.load();
      diagram.change(renameUsers);
      applyChanges = () => {
        database = {
          ...DIAGRAM,
          tables: DIAGRAM.tables.map((table) =>
            table.name === 'users' ? { ...table, name: 'people' } : table,
          ),
          foreignKeys: DIAGRAM.foreignKeys.map((key) =>
            key.referencedTable === 'users' ? { ...key, referencedTable: 'people' } : key,
          ),
        };
        return Promise.resolve();
      };

      await diagram.apply();

      expect(diagram.boxes().find((box) => box.name === 'people')).toMatchObject({ x: 400, y: 80 });
      expect(diagram.positions()['users']).toBeUndefined();
    });

    it('keeps every change when the engine rolled the batch back', async () => {
      const diagram = session();
      await diagram.load();
      diagram.change(addNote);
      diagram.change(dropOrders);
      applyChanges = () =>
        Promise.reject({
          kind: 'schemaChangeFailed',
          index: 1,
          last: 1,
          applied: 0,
          error: { kind: 'query', message: 'in use', code: '2BP01' },
        });

      await diagram.apply();

      expect(diagram.pending()).toEqual([addNote, dropOrders]);
      expect(diagram.applying()).toMatchObject({
        kind: 'failed',
        error: { kind: 'schemaChangeFailed', index: 1 },
      });
      expect(schemaChanges).toBe(0);
    });

    it('drops the changes the engine kept when a later one fails', async () => {
      const diagram = session();
      await diagram.load();
      diagram.change(addNote);
      diagram.change(dropOrders);
      applyChanges = () => {
        database = withNote();
        return Promise.reject({
          kind: 'schemaChangeFailed',
          index: 1,
          last: 1,
          applied: 1,
          error: { kind: 'query', message: 'in use', code: '3730' },
        });
      };

      await diagram.apply();

      expect(diagram.pending()).toEqual([dropOrders]);
      expect(diagram.view()?.columns.get('users')?.get('note')).toBeUndefined();
      expect(diagram.tables()[1].columns.map((c) => c.name)).toEqual(['id', 'name', 'note']);
      expect(diagram.applying()).toMatchObject({ kind: 'failed' });
      expect(schemaChanges).toBe(1);
    });

    it('clears a failed apply once the changes are edited', async () => {
      const diagram = session();
      await diagram.load();
      diagram.change(addNote);
      applyChanges = () =>
        Promise.reject({ kind: 'transactionFailed', error: { kind: 'cancelled' } });
      await diagram.apply();

      diagram.undo();

      expect(diagram.applying()).toEqual({ kind: 'idle' });
    });
  });
});
