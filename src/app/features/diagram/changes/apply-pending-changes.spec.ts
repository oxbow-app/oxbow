import { ColumnDef } from '@diagram/ipc/schema-change';
import { DiagramTable, SchemaDiagram } from '@diagram/ipc/schema-diagram';
import { StructureColumn } from '@structure/ipc/table-structure';
import { applyPendingChanges } from '@diagram/changes/apply-pending-changes';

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

const definition = (name: string, dataType = 'text'): ColumnDef => ({
  name,
  dataType,
  nullable: true,
  default: null,
  autoIncrement: false,
  onUpdate: null,
  collation: null,
  comment: null,
});

const table = (name: string, columns: StructureColumn[]): DiagramTable => ({
  name,
  kind: 'table',
  comment: null,
  columns,
  primaryKey: { name: `${name}_pkey`, columns: ['id'] },
  indexes: [
    {
      name: `${name}_pkey`,
      columns: ['id'],
      unique: true,
      primary: true,
      method: 'btree',
      predicate: null,
    },
  ],
});

const DIAGRAM: SchemaDiagram = {
  schema: 'public',
  tables: [
    table('orders', [column('id', true), column('user_id')]),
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
  ],
};

const tableNamed = (diagram: SchemaDiagram, name: string): DiagramTable => {
  const found = diagram.tables.find((candidate) => candidate.name === name);
  if (found === undefined) {
    throw new Error(`no table ${name}`);
  }
  return found;
};

describe('applyPendingChanges', () => {
  it('leaves the diagram as loaded without changes', () => {
    const view = applyPendingChanges(DIAGRAM, []);

    expect(view.diagram).toEqual(DIAGRAM);
    expect(view.tables.size).toBe(0);
  });

  it('adds a new table with its primary key, marked added', () => {
    const view = applyPendingChanges(DIAGRAM, [
      {
        kind: 'createTable',
        table: 'tags',
        columns: [definition('id', 'bigint'), definition('label')],
        primaryKey: ['id'],
      },
    ]);

    const tags = tableNamed(view.diagram, 'tags');
    expect(tags.columns.map((c) => [c.name, c.dataType, c.isPrimaryKey])).toEqual([
      ['id', 'bigint', true],
      ['label', 'text', false],
    ]);
    expect(tags.primaryKey?.columns).toEqual(['id']);
    expect(view.tables.get('tags')).toBe('added');
  });

  it('renames a table, the foreign keys that point at it and remembers its first name', () => {
    const view = applyPendingChanges(DIAGRAM, [
      { kind: 'renameTable', table: 'users', newName: 'people' },
      { kind: 'renameTable', table: 'people', newName: 'persons' },
    ]);

    expect(view.diagram.tables.map((t) => t.name)).toEqual(['orders', 'persons']);
    expect(view.diagram.foreignKeys[0].referencedTable).toBe('persons');
    expect(view.tables.get('persons')).toBe('edited');
    expect(view.originalNames).toEqual(new Map([['persons', 'users']]));
  });

  it('moves the marks of a renamed table with it', () => {
    const view = applyPendingChanges(DIAGRAM, [
      { kind: 'addColumn', table: 'orders', column: definition('note') },
      { kind: 'dropForeignKey', table: 'orders', name: 'orders_user_fkey' },
      { kind: 'renameTable', table: 'orders', newName: 'purchases' },
    ]);

    expect(view.columns.get('purchases')?.get('note')).toBe('added');
    expect(view.foreignKeys.get('purchases\u0000orders_user_fkey')).toBe('dropped');
    expect(view.diagram.foreignKeys[0].table).toBe('purchases');
  });

  it('keeps a dropped table, marked dropped, with its foreign keys', () => {
    const view = applyPendingChanges(DIAGRAM, [{ kind: 'dropTable', table: 'users' }]);

    expect(view.diagram.tables.map((t) => t.name)).toEqual(['orders', 'users']);
    expect(view.tables.get('users')).toBe('dropped');
    expect(view.foreignKeys.get('orders\u0000orders_user_fkey')).toBe('dropped');
  });

  it('forgets a new table dropped before it was applied', () => {
    const view = applyPendingChanges(DIAGRAM, [
      { kind: 'createTable', table: 'tags', columns: [definition('id')], primaryKey: [] },
      {
        kind: 'addForeignKey',
        table: 'tags',
        name: null,
        columns: ['id'],
        referencedTable: 'users',
        referencedColumns: ['id'],
        onUpdate: 'noAction',
        onDelete: 'noAction',
      },
      { kind: 'dropTable', table: 'tags' },
    ]);

    expect(view.diagram).toEqual(DIAGRAM);
    expect(view.tables.size).toBe(0);
    expect(view.foreignKeys.size).toBe(0);
  });

  it('adds a column at the end, marked added, and marks its table edited', () => {
    const view = applyPendingChanges(DIAGRAM, [
      { kind: 'addColumn', table: 'users', column: definition('email', 'varchar(120)') },
    ]);

    expect(tableNamed(view.diagram, 'users').columns.map((c) => c.name)).toEqual([
      'id',
      'name',
      'email',
    ]);
    expect(view.columns.get('users')?.get('email')).toBe('added');
    expect(view.tables.get('users')).toBe('edited');
  });

  it('renames a column in its keys, indexes and the foreign keys on both sides', () => {
    const view = applyPendingChanges(DIAGRAM, [
      { kind: 'renameColumn', table: 'users', column: 'id', newName: 'user_id' },
      { kind: 'renameColumn', table: 'orders', column: 'user_id', newName: 'buyer_id' },
    ]);

    const users = tableNamed(view.diagram, 'users');
    expect(users.columns[0].name).toBe('user_id');
    expect(users.primaryKey?.columns).toEqual(['user_id']);
    expect(users.indexes[0].columns).toEqual(['user_id']);
    expect(view.diagram.foreignKeys[0].columns).toEqual(['buyer_id']);
    expect(view.diagram.foreignKeys[0].referencedColumns).toEqual(['user_id']);
    expect(view.columns.get('users')?.get('user_id')).toBe('edited');
  });

  it('keeps a new column marked added through a rename and an alter', () => {
    const view = applyPendingChanges(DIAGRAM, [
      { kind: 'addColumn', table: 'users', column: definition('mail') },
      { kind: 'renameColumn', table: 'users', column: 'mail', newName: 'email' },
      {
        kind: 'alterColumn',
        table: 'users',
        before: definition('email'),
        after: { ...definition('email', 'varchar(80)'), nullable: false },
      },
    ]);

    const email = tableNamed(view.diagram, 'users').columns[2];
    expect([email.name, email.dataType, email.nullable]).toEqual(['email', 'varchar(80)', false]);
    expect(view.columns.get('users')).toEqual(new Map([['email', 'added']]));
  });

  it('changes the type, nullability and default of an altered column, marked edited', () => {
    const view = applyPendingChanges(DIAGRAM, [
      {
        kind: 'alterColumn',
        table: 'users',
        before: { ...definition('name'), dataType: 'integer' },
        after: { ...definition('name'), default: "'anonymous'", nullable: false },
      },
    ]);

    const name = tableNamed(view.diagram, 'users').columns[1];
    expect([name.dataType, name.nullable, name.default]).toEqual(['text', false, "'anonymous'"]);
    expect(view.columns.get('users')?.get('name')).toBe('edited');
  });

  it('keeps a dropped column marked dropped, and forgets a new one', () => {
    const view = applyPendingChanges(DIAGRAM, [
      { kind: 'dropColumn', table: 'users', column: 'name' },
      { kind: 'addColumn', table: 'users', column: definition('email') },
      { kind: 'dropColumn', table: 'users', column: 'email' },
    ]);

    expect(tableNamed(view.diagram, 'users').columns.map((c) => c.name)).toEqual(['id', 'name']);
    expect(view.columns.get('users')).toEqual(new Map([['name', 'dropped']]));
  });

  it('adds a foreign key with the default name, marked added', () => {
    const view = applyPendingChanges(DIAGRAM, [
      {
        kind: 'addForeignKey',
        table: 'users',
        name: null,
        columns: ['id'],
        referencedTable: 'orders',
        referencedColumns: ['id'],
        onUpdate: 'noAction',
        onDelete: 'restrict',
      },
    ]);

    const added = view.diagram.foreignKeys[1];
    expect(added).toMatchObject({
      name: 'users_id_fkey',
      schema: 'public',
      referencedSchema: 'public',
      referencedTable: 'orders',
      onDelete: 'restrict',
    });
    expect(view.foreignKeys.get('users\u0000users_id_fkey')).toBe('added');
  });

  it('marks a dropped foreign key and forgets a new one', () => {
    const view = applyPendingChanges(DIAGRAM, [
      { kind: 'dropForeignKey', table: 'orders', name: 'orders_user_fkey' },
      {
        kind: 'addForeignKey',
        table: 'orders',
        name: 'orders_buyer_fkey',
        columns: ['user_id'],
        referencedTable: 'users',
        referencedColumns: ['id'],
        onUpdate: 'noAction',
        onDelete: 'noAction',
      },
      { kind: 'dropForeignKey', table: 'orders', name: 'orders_buyer_fkey' },
    ]);

    expect(view.diagram.foreignKeys.map((key) => key.name)).toEqual(['orders_user_fkey']);
    expect(view.foreignKeys).toEqual(new Map([['orders\u0000orders_user_fkey', 'dropped']]));
  });

  it('adds an index with the default name and marks a dropped one', () => {
    const view = applyPendingChanges(DIAGRAM, [
      { kind: 'createIndex', table: 'users', name: null, columns: ['name'], unique: true },
      { kind: 'dropIndex', table: 'orders', name: 'orders_pkey' },
    ]);

    expect(tableNamed(view.diagram, 'users').indexes[1]).toMatchObject({
      name: 'users_name_key',
      columns: ['name'],
      unique: true,
      primary: false,
    });
    expect(view.indexes.get('users')?.get('users_name_key')).toBe('added');
    expect(view.indexes.get('orders')?.get('orders_pkey')).toBe('dropped');
  });

  it('never changes the loaded diagram', () => {
    const loaded = structuredClone(DIAGRAM);

    applyPendingChanges(loaded, [
      { kind: 'renameColumn', table: 'users', column: 'id', newName: 'user_id' },
      { kind: 'renameTable', table: 'users', newName: 'people' },
      { kind: 'dropTable', table: 'orders' },
    ]);

    expect(loaded).toEqual(DIAGRAM);
  });
});
