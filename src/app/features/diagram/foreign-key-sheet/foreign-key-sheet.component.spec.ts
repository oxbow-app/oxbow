import { ComponentFixture, TestBed } from '@angular/core/testing';
import { SchemaDiagram } from '@diagram/ipc/schema-diagram';
import { StructureColumn } from '@structure/ipc/table-structure';
import { DiagramSession } from '@diagram/diagram-session';
import { ForeignKeySheetComponent } from '@diagram/foreign-key-sheet/foreign-key-sheet.component';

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
      columns: [column('id', true)],
      primaryKey: { name: 'users_pkey', columns: ['id'] },
      indexes: [],
    },
  ],
  foreignKeys: [
    {
      name: 'orders_user_id_fkey',
      schema: 'public',
      table: 'orders',
      columns: ['user_id'],
      referencedSchema: 'public',
      referencedTable: 'users',
      referencedColumns: ['id'],
      onUpdate: 'noAction',
      onDelete: 'noAction',
    },
  ],
};

describe('ForeignKeySheetComponent', () => {
  let session: DiagramSession;
  let fixture: ComponentFixture<ForeignKeySheetComponent>;
  let element: HTMLElement;
  let closed: number;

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
    fixture = TestBed.createComponent(ForeignKeySheetComponent);
    fixture.componentRef.setInput('session', session);
    fixture.componentRef.setInput('request', {
      table: 'orders',
      column: 'user_id',
      referencedTable: 'users',
      referencedColumn: 'id',
    });
    closed = 0;
    fixture.componentInstance.closed.subscribe(() => closed++);
    element = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();
  });

  const field = <T extends HTMLElement>(id: string) =>
    element.querySelector<T>(`#foreign-key-sheet-${id}`)!;
  const submit = async () => {
    element.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
    await fixture.whenStable();
  };

  it('starts from a default name not taken in the table', () => {
    expect(field<HTMLInputElement>('name').value).toBe('orders_user_id_fkey_2');
  });

  it('adds the key with the chosen actions and closes', async () => {
    const onDelete = field<HTMLSelectElement>('on-delete');
    onDelete.value = 'setNull';
    onDelete.dispatchEvent(new Event('input'));
    onDelete.dispatchEvent(new Event('change'));
    await submit();

    expect(session.pending()).toEqual([
      {
        kind: 'addForeignKey',
        table: 'orders',
        name: 'orders_user_id_fkey_2',
        columns: ['user_id'],
        referencedTable: 'users',
        referencedColumns: ['id'],
        onDelete: 'setNull',
        onUpdate: 'noAction',
      },
    ]);
    expect(closed).toBe(1);
  });

  it('asks for a name before adding', async () => {
    const name = field<HTMLInputElement>('name');
    name.value = '';
    name.dispatchEvent(new Event('input'));
    await submit();

    expect(session.pending()).toEqual([]);
    expect(element.textContent).toContain('Name the foreign key.');
    expect(closed).toBe(0);
  });
});
