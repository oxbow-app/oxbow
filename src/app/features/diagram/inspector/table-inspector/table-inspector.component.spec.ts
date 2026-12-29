import { ComponentFixture, TestBed } from '@angular/core/testing';
import { SchemaDiagram } from '@diagram/ipc/schema-diagram';
import { StructureColumn } from '@structure/ipc/table-structure';
import { DiagramSession } from '@diagram/diagram-session';
import { TableInspectorComponent } from '@diagram/inspector/table-inspector/table-inspector.component';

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

const DIAGRAM: SchemaDiagram = {
  schema: 'public',
  tables: [
    {
      name: 'orders',
      kind: 'table',
      comment: null,
      columns: [column('id', true), column('user_id')],
      primaryKey: { name: 'orders_pkey', columns: ['id'] },
      indexes: [],
    },
    {
      name: 'users',
      kind: 'table',
      comment: null,
      columns: [column('id', true), column('name')],
      primaryKey: { name: 'users_pkey', columns: ['id'] },
      indexes: [
        {
          name: 'users_pkey',
          columns: ['id'],
          unique: true,
          primary: true,
          method: 'btree',
          predicate: null,
        },
      ],
    },
    {
      name: 'open_orders',
      kind: 'view',
      comment: null,
      columns: [column('id')],
      primaryKey: null,
      indexes: [],
    },
  ],
  foreignKeys: [],
};

describe('TableInspectorComponent', () => {
  let session: DiagramSession;
  let fixture: ComponentFixture<TableInspectorComponent>;
  let element: HTMLElement;

  beforeEach(async () => {
    session = new DiagramSession('public', {
      loadDiagram: () => Promise.resolve(DIAGRAM),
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
    await session.load();
    session.selected.set('users');
    fixture = TestBed.createComponent(TableInspectorComponent);
    fixture.componentRef.setInput('session', session);
    fixture.componentRef.setInput('tableName', 'users');
    element = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();
  });

  /** Types `value` into `field` and commits it, as Return or leaving the field does. */
  const commit = (field: HTMLInputElement | HTMLSelectElement, value: string) => {
    field.value = value;
    field.dispatchEvent(new Event('input'));
    field.dispatchEvent(new Event('change'));
  };
  const button = (label: string) =>
    element.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!;
  const buttonNamed = (text: string) =>
    [...element.querySelectorAll<HTMLButtonElement>('button')].find(
      (candidate) => candidate.textContent!.trim() === text,
    )!;
  const option = (name: string) =>
    [...element.querySelectorAll<HTMLElement>('[role="option"]')].find(
      (candidate) => candidate.querySelector('.row-name')!.textContent === name,
    )!;

  it('renames the table and keeps it selected', async () => {
    commit(element.querySelector<HTMLInputElement>('input[aria-label="Table name"]')!, 'people');

    expect(session.pending()).toEqual([{ kind: 'renameTable', table: 'users', newName: 'people' }]);
    expect(session.selected()).toBe('people');
  });

  it('ignores an empty table name and puts the name back', () => {
    const field = element.querySelector<HTMLInputElement>('input[aria-label="Table name"]')!;
    commit(field, '  ');

    expect(session.pending()).toEqual([]);
    expect(field.value).toBe('users');
  });

  it('drops the table', () => {
    button('Drop Table').click();

    expect(session.pending()).toEqual([{ kind: 'dropTable', table: 'users' }]);
  });

  it('adds a column and opens it to edit', async () => {
    button('Add Column').click();
    await fixture.whenStable();

    expect(session.pending()).toEqual([
      {
        kind: 'addColumn',
        table: 'users',
        column: {
          name: 'column',
          dataType: 'text',
          nullable: true,
          default: null,
          autoIncrement: false,
          onUpdate: null,
          collation: null,
          comment: null,
        },
      },
    ]);
    expect(element.querySelector('app-column-editor')).not.toBeNull();
    expect(option('column').getAttribute('data-mark')).toBe('added');
  });

  it('edits the type, default and nullability of the selected column', async () => {
    option('name').click();
    await fixture.whenStable();
    const editor = element.querySelector('app-column-editor')!;
    const [, type, fallback] = editor.querySelectorAll<HTMLInputElement>('input[oxTextField]');
    commit(type, 'varchar(80)');
    await fixture.whenStable();
    commit(fallback, "'anonymous'");
    await fixture.whenStable();
    const nullable = editor.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    nullable.click();
    await fixture.whenStable();

    expect(session.pending()).toEqual([
      {
        kind: 'alterColumn',
        table: 'users',
        before: {
          name: 'name',
          dataType: 'integer',
          nullable: true,
          default: null,
          autoIncrement: false,
          onUpdate: null,
          collation: null,
          comment: null,
        },
        after: {
          name: 'name',
          dataType: 'varchar(80)',
          nullable: false,
          default: "'anonymous'",
          autoIncrement: false,
          onUpdate: null,
          collation: null,
          comment: null,
        },
      },
    ]);
    expect(option('name').getAttribute('data-mark')).toBe('edited');
  });

  it('renames a column and keeps it open', async () => {
    option('name').click();
    await fixture.whenStable();
    const [name] = element
      .querySelector('app-column-editor')!
      .querySelectorAll<HTMLInputElement>('input[oxTextField]');
    commit(name, 'full_name');
    await fixture.whenStable();

    expect(session.pending()).toEqual([
      { kind: 'renameColumn', table: 'users', column: 'name', newName: 'full_name' },
    ]);
    expect(element.querySelector<HTMLInputElement>('app-column-editor input')!.value).toBe(
      'full_name',
    );
  });

  it('drops a column and shows it struck out, read-only', async () => {
    option('name').click();
    await fixture.whenStable();
    buttonNamed('Drop Column').click();
    await fixture.whenStable();

    expect(session.pending()).toEqual([{ kind: 'dropColumn', table: 'users', column: 'name' }]);
    expect(option('name').getAttribute('data-mark')).toBe('dropped');
    expect(buttonNamed('Drop Column').disabled).toBe(true);
  });

  it('asks for a column before adding an index, then names it', async () => {
    button('Add Index').click();
    await fixture.whenStable();
    buttonNamed('Add').click();
    await fixture.whenStable();
    expect(element.querySelector('app-index-list')!.textContent).toContain(
      'Choose at least one column.',
    );

    const name = [...element.querySelectorAll('app-index-list label.choice')].find((label) =>
      label.textContent!.includes('name'),
    )!;
    name.querySelector('input')!.click();
    element.querySelector<HTMLInputElement>('app-index-list input[oxSwitch]')!.click();
    await fixture.whenStable();
    buttonNamed('Add').click();
    await fixture.whenStable();

    expect(session.pending()).toEqual([
      {
        kind: 'createIndex',
        table: 'users',
        name: 'users_name_key',
        columns: ['name'],
        unique: true,
      },
    ]);
    expect(element.querySelector('app-index-list form')).toBeNull();
  });

  it('adds a foreign key to the primary key of the table it references', async () => {
    fixture.componentRef.setInput('tableName', 'orders');
    await fixture.whenStable();
    button('Add Foreign Key').click();
    await fixture.whenStable();
    const [columnSelect, tableSelect, , onDelete] = element.querySelectorAll<HTMLSelectElement>(
      'app-foreign-key-list select',
    );
    commit(columnSelect, 'user_id');
    commit(tableSelect, 'users');
    await fixture.whenStable();
    commit(onDelete, 'cascade');
    await fixture.whenStable();
    buttonNamed('Add').click();
    await fixture.whenStable();

    expect(session.pending()).toEqual([
      {
        kind: 'addForeignKey',
        table: 'orders',
        name: 'orders_user_id_fkey',
        columns: ['user_id'],
        referencedTable: 'users',
        referencedColumns: ['id'],
        onDelete: 'cascade',
        onUpdate: 'noAction',
      },
    ]);
    expect(element.querySelector('app-foreign-key-list .row')!.getAttribute('data-mark')).toBe(
      'added',
    );
  });

  it('sets the table comment, and removes it when emptied', async () => {
    const comment = element.querySelector<HTMLInputElement>('input[aria-label="Table comment"]')!;
    commit(comment, 'Everyone we know');
    await fixture.whenStable();
    commit(comment, '');
    await fixture.whenStable();

    expect(session.pending()).toEqual([{ kind: 'setTableComment', table: 'users', comment: null }]);
  });

  it('sets a column comment', async () => {
    option('name').click();
    await fixture.whenStable();
    const [, , , comment] = element
      .querySelector('app-column-editor')!
      .querySelectorAll<HTMLInputElement>('input[oxTextField]');
    commit(comment, 'Full name');
    await fixture.whenStable();

    expect(session.pending()).toMatchObject([
      { kind: 'alterColumn', table: 'users', after: { name: 'name', comment: 'Full name' } },
    ]);
  });

  it('asks before dropping a table another table points at, and drops the key with it', async () => {
    session.change({
      kind: 'addForeignKey',
      table: 'orders',
      name: 'orders_user_id_fkey',
      columns: ['user_id'],
      referencedTable: 'users',
      referencedColumns: ['id'],
      onUpdate: 'noAction',
      onDelete: 'noAction',
    });
    await fixture.whenStable();

    button('Drop Table').click();
    await fixture.whenStable();
    const sheet = element.querySelector('ox-confirm-sheet')!;
    expect(sheet.textContent).toContain('orders.user_id → users.id');
    expect(session.pending()).toHaveLength(1);

    buttonNamed('Drop Table').click();
    await fixture.whenStable();

    expect(session.pending()).toEqual([{ kind: 'dropTable', table: 'users' }]);
    session.undo();
    expect(session.pending()).toHaveLength(1);
  });

  it('drops nothing when the question is cancelled', async () => {
    session.change({
      kind: 'addForeignKey',
      table: 'orders',
      name: 'orders_user_id_fkey',
      columns: ['user_id'],
      referencedTable: 'users',
      referencedColumns: ['id'],
      onUpdate: 'noAction',
      onDelete: 'noAction',
    });
    option('id').click();
    await fixture.whenStable();
    buttonNamed('Drop Column').click();
    await fixture.whenStable();
    buttonNamed('Cancel').click();
    await fixture.whenStable();

    expect(element.querySelector('ox-confirm-sheet')).toBeNull();
    expect(session.pending()).toHaveLength(1);
  });

  it('shows a view read-only', async () => {
    fixture.componentRef.setInput('tableName', 'open_orders');
    await fixture.whenStable();

    expect(element.textContent).toContain('Views can’t be edited in the diagram.');
    expect(button('Add Column').disabled).toBe(true);
    expect(element.querySelector('app-index-list')).toBeNull();
  });
});
