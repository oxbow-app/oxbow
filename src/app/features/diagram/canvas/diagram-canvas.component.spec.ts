import { ComponentFixture, TestBed } from '@angular/core/testing';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { SchemaDiagram } from '@diagram/ipc/schema-diagram';
import { StructureColumn } from '@structure/ipc/table-structure';
import { DiagramCanvasComponent } from '@diagram/canvas/diagram-canvas.component';
import { DiagramSession } from '@diagram/diagram-session';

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
      name: 'orders_user_fkey',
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

describe('DiagramCanvasComponent', () => {
  let fixture: ComponentFixture<DiagramCanvasComponent>;
  let session: DiagramSession;
  let element: HTMLElement;
  let opened: { table: string; structure: boolean }[];
  const menus: NativeMenuItem[][] = [];

  beforeEach(async () => {
    TestBed.configureTestingModule({
      providers: [
        {
          provide: NativeMenuIpcService,
          useValue: { popup: async (items: NativeMenuItem[]) => void menus.push(items) },
        },
      ],
    });
    session = new DiagramSession('public', {
      loadDiagram: () => Promise.resolve(DIAGRAM),
      loadLayout: () =>
        Promise.resolve({ positions: { orders: { x: 400, y: 0 }, users: { x: 0, y: 0 } } }),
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
    fixture = TestBed.createComponent(DiagramCanvasComponent);
    fixture.componentRef.setInput('session', session);
    opened = [];
    fixture.componentInstance.openTable.subscribe((request) => opened.push(request));
    element = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();
  });

  const card = (name: string) =>
    element.querySelector<HTMLElement>(`app-table-card[data-table="${name}"]`)!;
  const pointer = (type: string, target: Element, x: number, y: number) =>
    target.dispatchEvent(
      new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: x, clientY: y }),
    );

  it('draws a card per table and a line per foreign key', () => {
    expect(
      [...element.querySelectorAll('app-table-card')].map((c) => c.getAttribute('data-table')),
    ).toEqual(['orders', 'users']);
    expect(card('orders').textContent).toContain('user_id');
    expect(element.querySelectorAll('path.edge')).toHaveLength(1);
  });

  it('marks the tables, columns and lines pending changes touch', async () => {
    session.change({ kind: 'dropColumn', table: 'orders', column: 'user_id' });
    session.change({ kind: 'dropForeignKey', table: 'orders', name: 'orders_user_fkey' });
    session.change({ kind: 'dropTable', table: 'users' });
    await fixture.whenStable();

    expect(card('orders').classList).toContain('edited');
    expect(card('orders').querySelector('[data-mark="dropped"]')?.textContent).toContain('user_id');
    expect(card('users').classList).toContain('dropped');
    expect(element.querySelector('path.edge')?.getAttribute('data-mark')).toBe('dropped');
  });

  describe('dragging a foreign key', () => {
    /** Makes `elementFromPoint` (jsdom has none) answer with `under` wherever the pointer is. */
    const pointAt = (under: Element | null) =>
      Object.defineProperty(document, 'elementFromPoint', {
        configurable: true,
        value: () => under,
      });
    const row = (table: string, column: string) =>
      card(table).querySelector<HTMLElement>(`[data-column="${column}"]`)!;

    afterEach(() => Reflect.deleteProperty(document, 'elementFromPoint'));

    it('asks for a key from a column to the column of another table it is dropped on', async () => {
      const handle = row('orders', 'user_id').querySelector('[data-link-handle]')!;
      const requests: unknown[] = [];
      fixture.componentInstance.linkRequested.subscribe((request) => requests.push(request));

      pointer('pointerdown', handle, 10, 10);
      pointAt(row('users', 'id'));
      pointer('pointermove', element, 40, 40);
      await fixture.whenStable();
      expect(element.querySelector('path.link-draft')).not.toBeNull();
      expect(row('users', 'id').classList).toContain('link-target');
      pointer('pointerup', element, 40, 40);
      await fixture.whenStable();

      expect(requests).toEqual([
        { table: 'orders', column: 'user_id', referencedTable: 'users', referencedColumn: 'id' },
      ]);
      expect(element.querySelector('path.link-draft')).toBeNull();
      expect(session.positions()['orders']).toEqual({ x: 400, y: 0 });
    });

    it('asks nothing when dropped on the same table or on the background', async () => {
      const handle = row('orders', 'user_id').querySelector('[data-link-handle]')!;
      const requests: unknown[] = [];
      fixture.componentInstance.linkRequested.subscribe((request) => requests.push(request));

      pointer('pointerdown', handle, 10, 10);
      pointAt(row('orders', 'id'));
      pointer('pointerup', element, 20, 20);
      pointer('pointerdown', handle, 10, 10);
      pointAt(element);
      pointer('pointerup', element, 20, 20);

      expect(requests).toEqual([]);
    });

    it('offers no handle on a table about to be dropped', async () => {
      session.change({ kind: 'dropTable', table: 'orders' });
      await fixture.whenStable();

      expect(card('orders').querySelector('[data-link-handle]')).toBeNull();
      expect(card('users').querySelector('[data-link-handle]')).not.toBeNull();
    });
  });

  it('moves a card dragged by its header, in diagram units', async () => {
    session.setViewport({ x: 0, y: 0, zoom: 2 });
    const header = card('orders').querySelector('[data-card-header]')!;

    pointer('pointerdown', header, 10, 10);
    pointer('pointermove', header, 30, 50);
    pointer('pointerup', header, 30, 50);
    await fixture.whenStable();

    expect(session.positions()['orders']).toEqual({ x: 410, y: 20 });
    expect(session.selected()).toBe('orders');
  });

  it('pans when the background is dragged, and deselects', async () => {
    session.selected.set('users');

    pointer('pointerdown', element, 100, 100);
    pointer('pointermove', element, 60, 130);

    expect(session.viewport()).toMatchObject({ x: -40, y: 30 });
    expect(session.selected()).toBeNull();
  });

  it('opens a table on double-click and on Enter, and moves the selection with the arrows', async () => {
    card('users').dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    expect(opened).toEqual([{ table: 'users', structure: false }]);

    element.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
    expect(session.selected()).toBe('orders');
    element.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    expect(opened.at(-1)).toEqual({ table: 'orders', structure: false });
  });

  it('offers Open and Open Structure on a card', async () => {
    card('orders').dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true }),
    );
    const items = menus.at(-1)!;
    expect(items.map((item) => item.kind === 'item' && item.text)).toEqual([
      'Open',
      'Open Structure',
    ]);

    const structure = items[1];
    if (structure.kind === 'item') {
      structure.choose();
    }
    expect(opened).toEqual([{ table: 'orders', structure: true }]);
  });

  it('zooms with a pinch and pans with a scroll', () => {
    element.dispatchEvent(
      new WheelEvent('wheel', { deltaX: 15, deltaY: 25, bubbles: true, cancelable: true }),
    );
    expect(session.viewport()).toEqual({ x: -15, y: -25, zoom: 1 });

    element.dispatchEvent(
      new WheelEvent('wheel', { deltaY: -50, ctrlKey: true, bubbles: true, cancelable: true }),
    );
    expect(session.viewport().zoom).toBeCloseTo(Math.exp(0.5));
  });
});
