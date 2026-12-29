import { ColumnDef, SchemaChange } from '@diagram/ipc/schema-change';
import { appendChange } from '@diagram/changes/append-change';

const column = (name: string, dataType = 'text'): ColumnDef => ({
  name,
  dataType,
  nullable: true,
  default: null,
  autoIncrement: false,
  onUpdate: null,
  collation: null,
  comment: null,
});

const appendAll = (...changes: SchemaChange[]): SchemaChange[] =>
  changes.reduce<SchemaChange[]>((pending, change) => appendChange(pending, change), []);

const createTags: SchemaChange = {
  kind: 'createTable',
  table: 'tags',
  columns: [column('id', 'bigint'), column('label')],
  primaryKey: ['id'],
};

describe('appendChange', () => {
  it('adds a change to an existing table at the end', () => {
    expect(
      appendAll(
        { kind: 'dropColumn', table: 'users', column: 'note' },
        { kind: 'renameTable', table: 'users', newName: 'people' },
      ),
    ).toEqual([
      { kind: 'dropColumn', table: 'users', column: 'note' },
      { kind: 'renameTable', table: 'users', newName: 'people' },
    ]);
  });

  it('renames a new column inside its addColumn', () => {
    expect(
      appendAll(
        { kind: 'addColumn', table: 'users', column: column('mail') },
        { kind: 'renameColumn', table: 'users', column: 'mail', newName: 'email' },
      ),
    ).toEqual([{ kind: 'addColumn', table: 'users', column: column('email') }]);
  });

  it('alters a new column inside its addColumn', () => {
    const after = { ...column('email', 'varchar(80)'), nullable: false };

    expect(
      appendAll(
        { kind: 'addColumn', table: 'users', column: column('email') },
        { kind: 'alterColumn', table: 'users', before: column('email'), after },
      ),
    ).toEqual([{ kind: 'addColumn', table: 'users', column: after }]);
  });

  it('forgets a new column dropped before it was applied', () => {
    expect(
      appendAll(
        { kind: 'addColumn', table: 'users', column: column('email') },
        { kind: 'dropColumn', table: 'users', column: 'email' },
      ),
    ).toEqual([]);
  });

  it('does not fold a column change past a later change that uses the column', () => {
    const index: SchemaChange = {
      kind: 'createIndex',
      table: 'users',
      name: 'users_email_idx',
      columns: ['email'],
      unique: false,
    };

    expect(
      appendAll({ kind: 'addColumn', table: 'users', column: column('email') }, index, {
        kind: 'renameColumn',
        table: 'users',
        column: 'email',
        newName: 'mail',
      }),
    ).toHaveLength(3);
  });

  it('merges two alters of the same column, and drops them when the second undoes the first', () => {
    const before = column('name');
    const wider = column('name', 'varchar(200)');
    const required = { ...wider, nullable: false };

    expect(
      appendAll(
        { kind: 'alterColumn', table: 'users', before, after: wider },
        { kind: 'alterColumn', table: 'users', before: wider, after: required },
      ),
    ).toEqual([{ kind: 'alterColumn', table: 'users', before, after: required }]);
    expect(
      appendAll(
        { kind: 'alterColumn', table: 'users', before, after: wider },
        { kind: 'alterColumn', table: 'users', before: wider, after: before },
      ),
    ).toEqual([]);
  });

  it('edits the columns of a new table inside its createTable, primary key included', () => {
    expect(
      appendAll(
        createTags,
        { kind: 'renameColumn', table: 'tags', column: 'id', newName: 'tag_id' },
        { kind: 'dropColumn', table: 'tags', column: 'label' },
      ),
    ).toEqual([
      {
        kind: 'createTable',
        table: 'tags',
        columns: [column('tag_id', 'bigint')],
        primaryKey: ['tag_id'],
      },
    ]);
  });

  it('renames a new table in every change to it, foreign keys that point at it included', () => {
    const pointer: SchemaChange = {
      kind: 'addForeignKey',
      table: 'posts',
      name: 'posts_tag_fkey',
      columns: ['tag_id'],
      referencedTable: 'tags',
      referencedColumns: ['id'],
      onUpdate: 'noAction',
      onDelete: 'noAction',
    };

    expect(
      appendAll(
        createTags,
        { kind: 'addColumn', table: 'tags', column: column('color') },
        pointer,
        { kind: 'renameTable', table: 'tags', newName: 'labels' },
      ),
    ).toEqual([
      { ...createTags, table: 'labels' },
      { kind: 'addColumn', table: 'labels', column: column('color') },
      { ...pointer, referencedTable: 'labels' },
    ]);
  });

  it('forgets a new table dropped before it was applied, and every change to it', () => {
    expect(
      appendAll(
        { kind: 'dropColumn', table: 'users', column: 'note' },
        createTags,
        { kind: 'addColumn', table: 'tags', column: column('color') },
        {
          kind: 'addForeignKey',
          table: 'posts',
          name: 'posts_tag_fkey',
          columns: ['tag_id'],
          referencedTable: 'tags',
          referencedColumns: ['id'],
          onUpdate: 'noAction',
          onDelete: 'noAction',
        },
        { kind: 'dropTable', table: 'tags' },
      ),
    ).toEqual([{ kind: 'dropColumn', table: 'users', column: 'note' }]);
  });

  it('keeps a table dropped and created again with the same name as two changes', () => {
    expect(
      appendAll({ kind: 'dropTable', table: 'tags' }, createTags, {
        kind: 'renameTable',
        table: 'tags',
        newName: 'labels',
      }),
    ).toHaveLength(3);
  });

  it('forgets a new index or foreign key dropped before it was applied', () => {
    expect(
      appendAll(
        {
          kind: 'createIndex',
          table: 'users',
          name: 'users_name_idx',
          columns: ['name'],
          unique: false,
        },
        {
          kind: 'addForeignKey',
          table: 'orders',
          name: 'orders_user_fkey',
          columns: ['user_id'],
          referencedTable: 'users',
          referencedColumns: ['id'],
          onUpdate: 'noAction',
          onDelete: 'cascade',
        },
        { kind: 'dropIndex', table: 'users', name: 'users_name_idx' },
        { kind: 'dropForeignKey', table: 'orders', name: 'orders_user_fkey' },
      ),
    ).toEqual([]);
  });

  it('drops an existing index at the end', () => {
    expect(appendAll({ kind: 'dropIndex', table: 'users', name: 'users_name_idx' })).toEqual([
      { kind: 'dropIndex', table: 'users', name: 'users_name_idx' },
    ]);
  });
});
