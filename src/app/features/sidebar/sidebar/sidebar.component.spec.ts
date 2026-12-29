import { signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { SavedQuery } from '@queries/ipc/saved-query';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { SchemaTree as SchemaTreeData } from '@core/ipc/sessions/schema/schema-tree';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { SavedQueriesIpcService } from '@queries/ipc/saved-queries-ipc.service';
import { QueryFolder } from '@queries/ipc/query-folder';
import { SchemaObjects } from '@schema/ipc/schema-objects';
import { SchemaObjectsIpcService } from '@schema/ipc/schema-objects-ipc.service';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { ImportSheetService } from '@data-import/import-sheet.service';
import { TableSelection } from '@schema/models/table-selection';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { QuerySessionsService } from '@query-tabs/query-sessions.service';
import { SidebarComponent } from './sidebar.component';

const oneSchema: SchemaTreeData = {
  schemas: [
    {
      name: 'public',
      tables: [
        { name: 'users', kind: 'table' },
        { name: 'orders', kind: 'table' },
        { name: 'order_totals', kind: 'view' },
        { name: 'daily_sales', kind: 'materializedView' },
      ],
    },
  ],
};

const twoSchemas: SchemaTreeData = {
  schemas: [
    oneSchema.schemas[0],
    {
      name: 'audit',
      tables: [
        { name: 'events', kind: 'table' },
        { name: 'logins', kind: 'table' },
      ],
    },
  ],
};

const userColumns: ColumnMeta[] = [
  { name: 'id', typeName: 'int8', nullable: false, isPrimaryKey: true },
  { name: 'email', typeName: 'varchar', nullable: false, isPrimaryKey: false },
  { name: 'nickname', typeName: 'text', nullable: true, isPrimaryKey: false },
];

const connection: ConnectionConfig = {
  id: 'c1',
  name: 'Local',
  engine: 'postgres',
  host: 'localhost',
  port: 5432,
  user: 'u',
  database: null,
  tls: 'prefer',
  caFile: null,
  clientCertificate: null,
  secretRef: null,
  ssh: null,
  queryTimeoutSeconds: null,
  readOnly: false,
};

const query = (id: string, name: string, sql = `select '${name}'`): SavedQuery => ({
  id,
  connectionId: 'c1',
  name,
  sql,
  updatedAtMs: 1,
  folderId: null,
});

const noObjects: SchemaObjects = { routines: [], sequences: [], enums: [], events: [] };

const publicObjects: SchemaObjects = {
  routines: [
    {
      name: 'add',
      kind: 'function',
      arguments: 'a integer, b integer',
      signature: 'integer, integer',
      returnType: 'integer',
      language: 'sql',
    },
    {
      name: 'purge',
      kind: 'procedure',
      arguments: '',
      signature: '',
      returnType: null,
      language: 'plpgsql',
    },
  ],
  sequences: [
    {
      name: 'orders_id_seq',
      dataType: 'bigint',
      increment: '1',
      lastValue: null,
      ownedBy: 'orders.id',
    },
  ],
  enums: [{ name: 'mood', labels: ['sad', 'ok'] }],
  events: [],
};

class FakeSchemaObjects {
  loadSchemaObjects = vi.fn<(sessionId: string, schema: string) => Promise<SchemaObjects>>();
  loadObjectDefinition = vi.fn<(...args: unknown[]) => Promise<string>>();
}

class FakeSessions {
  loadSchema = vi.fn<(sessionId: string) => Promise<SchemaTreeData>>();
  loadColumns =
    vi.fn<(sessionId: string, schema: string, table: string) => Promise<ColumnMeta[]>>();
}

/** An in-memory backend for the saved queries commands. */
class FakeSavedQueries {
  stored: SavedQuery[] = [query('q1', 'Late shipments'), query('q2', 'Top customers')];
  private next = 3;
  list = vi.fn(async (_connectionId: string) => [...this.stored]);
  save = vi.fn(
    async (draft: {
      connectionId: string;
      id?: string;
      name: string;
      sql: string;
      folderId?: string | null;
    }) => {
      const before = this.stored.find((existing) => existing.id === draft.id);
      const saved = {
        ...query(draft.id ?? `q${this.next++}`, draft.name, draft.sql),
        folderId: before?.folderId ?? draft.folderId ?? null,
      };
      const known = before !== undefined;
      this.stored = known
        ? this.stored.map((existing) => (existing.id === saved.id ? saved : existing))
        : [...this.stored, saved];
      return saved;
    },
  );
  rename = vi.fn(async (_connectionId: string, id: string, name: string) => {
    const found = this.stored.find((existing) => existing.id === id)!;
    const renamed = { ...found, name };
    this.stored = this.stored.map((existing) => (existing.id === id ? renamed : existing));
    return renamed;
  });
  delete = vi.fn(async (_connectionId: string, id: string) => {
    this.stored = this.stored.filter((existing) => existing.id !== id);
  });
  move = vi.fn(async (_connectionId: string, id: string, folderId: string | null) => {
    const moved = { ...this.stored.find((existing) => existing.id === id)!, folderId };
    this.stored = this.stored.map((existing) => (existing.id === id ? moved : existing));
    return moved;
  });

  order: string[] = [];
  loadOrder = vi.fn(async (_connectionId: string) => this.order);
  saveOrder = vi.fn(async (_connectionId: string, order: string[]) => {
    this.order = order;
  });

  folders: QueryFolder[] = [];
  private nextFolder = 1;
  listFolders = vi.fn(async (_connectionId: string) => [...this.folders]);
  createFolder = vi.fn(async (_connectionId: string, name: string) => {
    const folder = { id: `f${this.nextFolder++}`, name, collapsed: false };
    this.folders = [...this.folders, folder];
    return folder;
  });
  renameFolder = vi.fn(async (_connectionId: string, id: string, name: string) => {
    const renamed = { ...this.folders.find((folder) => folder.id === id)!, name };
    this.folders = this.folders.map((folder) => (folder.id === id ? renamed : folder));
    return renamed;
  });
  setFolderCollapsed = vi.fn(async (_connectionId: string, id: string, collapsed: boolean) => {
    this.folders = this.folders.map((folder) =>
      folder.id === id ? { ...folder, collapsed } : folder,
    );
  });
  deleteFolder = vi.fn(async (_connectionId: string, id: string) => {
    this.folders = this.folders.filter((folder) => folder.id !== id);
    this.stored = this.stored.map((existing) =>
      existing.folderId === id ? { ...existing, folderId: null } : existing,
    );
  });
}

describe('SidebarComponent', () => {
  const nativeMenus = {
    popup: vi.fn<
      (items: readonly NativeMenuItem[], at?: { x: number; y: number }) => Promise<void>
    >(async () => undefined),
  };
  let sessions: FakeSessions;
  let savedIpc: FakeSavedQueries;
  let schemaObjects: FakeSchemaObjects;
  let opened: TableSelection[];
  let imports: { start: ReturnType<typeof vi.fn>; available: () => boolean };

  beforeEach(() => {
    imports = { start: vi.fn(async () => undefined), available: () => true };
    localStorage.clear();
    sessions = new FakeSessions();
    sessions.loadSchema.mockResolvedValue(oneSchema);
    sessions.loadColumns.mockResolvedValue(userColumns);
    savedIpc = new FakeSavedQueries();
    schemaObjects = new FakeSchemaObjects();
    schemaObjects.loadSchemaObjects.mockResolvedValue(noObjects);
    opened = [];
    TestBed.configureTestingModule({
      providers: [
        { provide: NativeMenuIpcService, useValue: nativeMenus },
        { provide: SessionsIpcService, useValue: sessions },
        { provide: SavedQueriesIpcService, useValue: savedIpc },
        { provide: SchemaObjectsIpcService, useValue: schemaObjects },
        { provide: ImportSheetService, useValue: imports },
        {
          provide: SessionStateService,
          useValue: {
            connection: signal(connection),
            sessionId: signal<string | null>('s1'),
            updateTimeZone: () => undefined,
            onSessionClosed: () => undefined,
          },
        },
      ],
    });
  });

  async function render(
    sessionId = 's1',
    filter = '',
    waitForLoad = true,
  ): Promise<ComponentFixture<SidebarComponent>> {
    const fixture = TestBed.createComponent(SidebarComponent);
    fixture.componentRef.setInput('sessionId', sessionId);
    fixture.componentRef.setInput('filter', filter);
    fixture.componentInstance.openTable.subscribe((table) => opened.push(table));
    if (waitForLoad) {
      await settle(fixture);
    } else {
      fixture.detectChanges();
    }
    return fixture;
  }

  async function settle(fixture: ComponentFixture<unknown>): Promise<void> {
    for (let pass = 0; pass < 5; pass++) {
      fixture.detectChanges();
      await fixture.whenStable();
    }
  }

  const root = (fixture: ComponentFixture<unknown>): HTMLElement => fixture.nativeElement;

  const section = (fixture: ComponentFixture<unknown>, id: string): HTMLElement =>
    root(fixture).querySelector<HTMLElement>(`app-sidebar-section[data-section="${id}"]`)!;

  const text = (element: Element | null | undefined): string =>
    (element?.textContent ?? '').replace(/\s+/g, ' ').trim();

  const labelsIn = (fixture: ComponentFixture<unknown>, id: string): string[] =>
    [...section(fixture, id).querySelectorAll('li > .row .label')].map(text);

  function item(fixture: ComponentFixture<unknown>, label: string): HTMLElement {
    const found = [...root(fixture).querySelectorAll<HTMLElement>('li')].find(
      (li) => text(li.querySelector(':scope > .row .label')) === label,
    );
    if (found === undefined) {
      throw new Error(`No row labelled ${label}`);
    }
    return found;
  }

  const rowOf = (fixture: ComponentFixture<unknown>, label: string): HTMLElement =>
    item(fixture, label).querySelector<HTMLElement>(':scope > .row')!;

  const header = (fixture: ComponentFixture<unknown>, id: string): HTMLButtonElement =>
    section(fixture, id).querySelector<HTMLButtonElement>('.toggle')!;

  /** "Tables 2": the section's heading and count, as read aloud. */
  const headerText = (fixture: ComponentFixture<unknown>, id: string): string =>
    [...header(fixture, id).querySelectorAll('.heading, .count')].map(text).join(' ');

  async function press(
    fixture: ComponentFixture<unknown>,
    key: string,
    target: Element | null = document.activeElement,
  ): Promise<void> {
    target?.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
    await settle(fixture);
  }

  async function dblclick(fixture: ComponentFixture<unknown>, element: Element): Promise<void> {
    (element as HTMLElement).click();
    (element as HTMLElement).click();
    element.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    await settle(fixture);
  }

  describe('sections', () => {
    it('shows Tables, Views and Queries with their counts', async () => {
      const fixture = await render();

      expect(headerText(fixture, 'tables')).toBe('Tables 2');
      expect(headerText(fixture, 'views')).toBe('Views 2');
      expect(headerText(fixture, 'queries')).toBe('Queries 2');
      expect(labelsIn(fixture, 'tables')).toEqual(['users', 'orders']);
      expect(labelsIn(fixture, 'views')).toEqual(['order_totals', 'daily_sales']);
      expect(labelsIn(fixture, 'queries')).toEqual(['Top customers', 'Late shipments']);
    });

    it('gives each section a body of its own to scroll', async () => {
      const fixture = await render();

      for (const id of ['tables', 'views', 'queries']) {
        const body = section(fixture, id).querySelector<HTMLElement>('.body')!;
        expect(body.querySelector('[role="tree"], ul')).not.toBeNull();
        expect(getComputedStyle(body).overflowY).toBe('scroll');
      }
    });

    it('collapses and expands a section from its header and remembers it', async () => {
      const fixture = await render();
      header(fixture, 'tables').click();
      await settle(fixture);

      expect(header(fixture, 'tables').getAttribute('aria-expanded')).toBe('false');
      expect(section(fixture, 'tables').querySelector<HTMLElement>('.body')!.hidden).toBe(true);
      expect(section(fixture, 'tables').hasAttribute('data-expanded')).toBe(false);
      expect(JSON.parse(localStorage.getItem('oxbow.sidebarSections')!).collapsed.tables).toBe(
        true,
      );

      header(fixture, 'tables').click();
      await settle(fixture);
      expect(section(fixture, 'tables').hasAttribute('data-expanded')).toBe(true);
    });

    it('puts a divider only between expanded sections', async () => {
      const fixture = await render();
      expect(root(fixture).querySelectorAll('[role="separator"]').length).toBe(2);

      header(fixture, 'views').click();
      await settle(fixture);
      const dividers = root(fixture).querySelectorAll('[role="separator"]');
      expect(dividers.length).toBe(1);
      expect(dividers[0].getAttribute('aria-label')).toBe('Resize Tables and Queries');
    });

    it('moves height between the sections around a divider with the arrow keys', async () => {
      const fixture = await render();
      const heights: Record<string, number> = { tables: 300, views: 100, queries: 100 };
      for (const id of Object.keys(heights)) {
        vi.spyOn(section(fixture, id), 'getBoundingClientRect').mockReturnValue({
          height: heights[id],
        } as DOMRect);
      }
      const divider = root(fixture).querySelector<HTMLElement>('[role="separator"]')!;

      await press(fixture, 'ArrowDown', divider);

      expect(root(fixture).style.getPropertyValue('--grow-tables')).toBe('328');
      expect(root(fixture).style.getPropertyValue('--grow-views')).toBe('72');
      expect(root(fixture).style.getPropertyValue('--grow-queries')).toBe('100');
      expect(JSON.parse(localStorage.getItem('oxbow.sidebarSections')!).weights.tables).toBe(328);
    });

    it('shows a "+" for each section, and Refresh for the schema', async () => {
      const fixture = await render();
      const actions = (id: string): string[] =>
        [...section(fixture, id).querySelectorAll('.actions button')].map(
          (button) => button.getAttribute('aria-label') ?? '',
        );

      expect(actions('tables')).toEqual([
        'Open Diagram',
        'Import Data…',
        'Refresh Schema',
        'New Table…',
      ]);
      expect(actions('views')).toEqual(['New View…']);
      expect(actions('queries')).toEqual(['Sort Queries (Manual)', 'New Folder', 'New Query']);
    });

    it('opens a query tab with a CREATE TABLE template from the Tables "+"', async () => {
      const fixture = await render();
      section(fixture, 'tables')
        .querySelector<HTMLButtonElement>('[aria-label="New Table…"]')!
        .click();
      await settle(fixture);

      const tabs = TestBed.inject(TabsService);
      const script = TestBed.inject(QuerySessionsService).get(tabs.activeId()!)?.script();
      expect(script).toContain('CREATE TABLE');
    });
  });

  describe('schema objects', () => {
    beforeEach(() => schemaObjects.loadSchemaObjects.mockResolvedValue(publicObjects));

    it('hides the Objects section for a schema with none', async () => {
      schemaObjects.loadSchemaObjects.mockResolvedValue(noObjects);
      const fixture = await render();

      expect(root(fixture).querySelector('[data-section="objects"]')).toBeNull();
    });

    it('lists the groups that have objects after Views, loading the only schema at once', async () => {
      const fixture = await render();

      expect(schemaObjects.loadSchemaObjects).toHaveBeenCalledExactlyOnceWith('s1', 'public');
      expect(headerText(fixture, 'objects')).toBe('Objects 4');
      expect(labelsIn(fixture, 'objects')).toEqual([
        'Functions',
        'Procedures',
        'Sequences',
        'Types',
      ]);
    });

    it('shows each object with its muted detail once its group is opened', async () => {
      const fixture = await render();
      rowOf(fixture, 'Functions').click();
      rowOf(fixture, 'Types').click();
      await settle(fixture);

      const detail = (label: string) => text(rowOf(fixture, label).querySelector('.detail'));
      expect(detail('add')).toBe('(a integer, b integer) → integer');
      expect(detail('mood')).toBe('2 labels');
    });

    it('opens a function in a definition tab on double-click, with its signature', async () => {
      const fixture = await render();
      rowOf(fixture, 'Functions').click();
      await settle(fixture);

      await dblclick(fixture, rowOf(fixture, 'add'));

      const active = TestBed.inject(TabsService).active();
      expect(active?.kind === 'definition' ? active.object : null).toEqual({
        schema: 'public',
        ref: { kind: 'function', name: 'add', signature: 'integer, integer' },
      });
      expect(root(fixture).querySelector('app-object-definition-sheet')).toBeNull();
    });

    it('opens a sequence in the read-only definition sheet', async () => {
      schemaObjects.loadObjectDefinition.mockResolvedValue('CREATE SEQUENCE orders_id_seq;');
      const fixture = await render();
      rowOf(fixture, 'Sequences').click();
      await settle(fixture);

      await dblclick(fixture, rowOf(fixture, 'orders_id_seq'));

      expect(schemaObjects.loadObjectDefinition).toHaveBeenCalledWith('s1', 'public', {
        kind: 'sequence',
        name: 'orders_id_seq',
      });
      expect(root(fixture).querySelector('app-object-definition-sheet')).not.toBeNull();
    });

    it('shows a failed definition inline', async () => {
      schemaObjects.loadObjectDefinition.mockRejectedValue({
        kind: 'query',
        message: 'boom',
        code: null,
      });
      const fixture = await render();
      rowOf(fixture, 'Sequences').click();
      await settle(fixture);

      await dblclick(fixture, rowOf(fixture, 'orders_id_seq'));

      expect(
        text(root(fixture).querySelector('app-object-definition-sheet ox-error-message')),
      ).toContain('boom');
    });

    it('offers Open Definition and Copy Name in the native menu', async () => {
      const fixture = await render();
      rowOf(fixture, 'Sequences').click();
      await settle(fixture);

      rowOf(fixture, 'orders_id_seq').dispatchEvent(
        new MouseEvent('contextmenu', { bubbles: true, cancelable: true }),
      );
      await settle(fixture);

      const items = nativeMenus.popup.mock.calls.at(-1)![0];
      expect(items.flatMap((entry) => (entry.kind === 'item' ? [entry.text] : []))).toEqual([
        'Open Definition',
        'Copy Name',
        'Refresh',
      ]);
    });

    it('opens the same menu from the keyboard, under the row', async () => {
      const fixture = await render();
      rowOf(fixture, 'Sequences').click();
      await settle(fixture);

      const key = new KeyboardEvent('keydown', {
        key: 'ContextMenu',
        bubbles: true,
        cancelable: true,
      });
      item(fixture, 'orders_id_seq').dispatchEvent(key);
      await settle(fixture);

      expect(key.defaultPrevented).toBe(true);
      const [items, at] = nativeMenus.popup.mock.calls.at(-1)!;
      expect(items.flatMap((entry) => (entry.kind === 'item' ? [entry.text] : []))).toEqual([
        'Open Definition',
        'Copy Name',
        'Refresh',
      ]);
      expect(at).toEqual({ x: expect.any(Number), y: expect.any(Number) });
    });

    it('filters objects by name, opening their groups', async () => {
      const fixture = await render('s1', 'mo');

      expect(labelsIn(fixture, 'objects')).toEqual(['Types', 'mood']);
    });

    it('reloads the objects on Refresh', async () => {
      const fixture = await render();

      fixture.componentInstance['browser'].refresh();
      await settle(fixture);

      expect(schemaObjects.loadSchemaObjects).toHaveBeenCalledTimes(2);
    });

    it('loads a schema of a multi-schema database when its Objects row opens', async () => {
      sessions.loadSchema.mockResolvedValue(twoSchemas);
      const fixture = await render();
      expect(schemaObjects.loadSchemaObjects).not.toHaveBeenCalled();

      const rows = [...section(fixture, 'objects').querySelectorAll<HTMLElement>('li > .row')];
      rows.find((row) => text(row.querySelector('.label')) === 'audit')!.click();
      await settle(fixture);

      expect(schemaObjects.loadSchemaObjects).toHaveBeenCalledExactlyOnceWith('s1', 'audit');
    });
  });

  describe('schemas', () => {
    it('lists a single schema flat', async () => {
      const fixture = await render();
      expect(root(fixture).querySelector('svg.kind-schema')).toBeNull();
    });

    it('groups tables by schema when there are several, opening the first', async () => {
      sessions.loadSchema.mockResolvedValue(twoSchemas);
      const fixture = await render();

      expect(labelsIn(fixture, 'tables')).toEqual(['public', 'users', 'orders', 'audit']);
      expect(text(rowOf(fixture, 'audit').querySelector('.count'))).toBe('2');
      expect(headerText(fixture, 'tables')).toBe('Tables 4');
      expect(labelsIn(fixture, 'views')).toEqual(['public', 'order_totals', 'daily_sales']);
    });

    it('toggles a schema row on click', async () => {
      sessions.loadSchema.mockResolvedValue(twoSchemas);
      const fixture = await render();
      rowOf(fixture, 'audit').click();
      await settle(fixture);

      expect(labelsIn(fixture, 'tables')).toContain('events');
      expect(opened).toEqual([]);
    });

    it('keeps the expansion of a session when the sidebar is recreated', async () => {
      sessions.loadSchema.mockResolvedValue(twoSchemas);
      const first = await render('s1');
      rowOf(first, 'audit').click();
      await settle(first);
      first.destroy();

      const second = await render('s1');
      expect(labelsIn(second, 'tables')).toContain('events');
      const other = await render('s2');
      expect(labelsIn(other, 'tables')).not.toContain('events');
    });
  });

  describe('table clicks', () => {
    it('opens a table on a single click without expanding it', async () => {
      const fixture = await render();
      // A real mouse press: pointerdown, then click, the order WKWebView and Chrome both deliver.
      rowOf(fixture, 'orders').dispatchEvent(
        new PointerEvent('pointerdown', { bubbles: true, button: 0 }),
      );
      rowOf(fixture, 'orders').click();
      await settle(fixture);

      expect(opened).toEqual([{ schema: 'public', table: 'orders', kind: 'table' }]);
      expect(item(fixture, 'orders').getAttribute('aria-expanded')).toBe('false');
      expect(item(fixture, 'orders').getAttribute('aria-selected')).toBe('true');
      expect(sessions.loadColumns).not.toHaveBeenCalled();
    });

    it('reports the kind of a view', async () => {
      const fixture = await render();
      rowOf(fixture, 'daily_sales').click();
      expect(opened).toEqual([
        { schema: 'public', table: 'daily_sales', kind: 'materializedView' },
      ]);
    });

    it('expands a table to its columns from the chevron, without opening it', async () => {
      const fixture = await render();
      rowOf(fixture, 'users')
        .querySelector<SVGElement>('.chevron')!
        .dispatchEvent(new MouseEvent('click', { bubbles: true }));
      await settle(fixture);

      expect(opened).toEqual([]);
      expect(sessions.loadColumns).toHaveBeenCalledWith('s1', 'public', 'users');
      expect(text(rowOf(fixture, 'id').querySelector('.count'))).toBe('int8, not null');
      expect(rowOf(fixture, 'id').querySelector('svg')).not.toBeNull();
      expect(rowOf(fixture, 'email').querySelector('svg')).toBeNull();
      expect(text(rowOf(fixture, 'users').querySelector('.count'))).toBe('3');
    });

    it('expands on double-click and collapses on the next one', async () => {
      const fixture = await render();
      await dblclick(fixture, rowOf(fixture, 'users'));
      expect(labelsIn(fixture, 'tables')).toContain('email');

      await dblclick(fixture, rowOf(fixture, 'users'));
      expect(labelsIn(fixture, 'tables')).not.toContain('email');
      expect(sessions.loadColumns).toHaveBeenCalledTimes(1);
    });

    it('shows a retry row when columns fail', async () => {
      sessions.loadColumns.mockRejectedValueOnce({ kind: 'connectionLost', message: 'x' });
      const fixture = await render();
      await dblclick(fixture, rowOf(fixture, 'users'));
      expect(labelsIn(fixture, 'tables')).toContain('Couldn’t load columns Retry');

      rowOf(fixture, 'Couldn’t load columns Retry').click();
      await settle(fixture);
      expect(labelsIn(fixture, 'tables')).toContain('email');
    });

    it('opens on Enter and expands and collapses with the arrows', async () => {
      const fixture = await render();
      item(fixture, 'users').focus();
      await press(fixture, 'ArrowDown');
      expect(document.activeElement).toBe(item(fixture, 'orders'));

      await press(fixture, 'Enter');
      expect(opened).toEqual([{ schema: 'public', table: 'orders', kind: 'table' }]);

      await press(fixture, 'ArrowRight');
      expect(sessions.loadColumns).toHaveBeenCalledWith('s1', 'public', 'orders');
      expect(labelsIn(fixture, 'tables')).toContain('email');
      await press(fixture, 'ArrowLeft');
      expect(labelsIn(fixture, 'tables')).not.toContain('email');
    });

    it('selects one row across Tables and Views', async () => {
      const fixture = await render();
      rowOf(fixture, 'orders').click();
      await settle(fixture);
      rowOf(fixture, 'order_totals').click();
      await settle(fixture);

      expect(item(fixture, 'orders').getAttribute('aria-selected')).not.toBe('true');
      expect(item(fixture, 'order_totals').getAttribute('aria-selected')).toBe('true');
    });
  });

  describe('loading, errors and filter', () => {
    it('shows skeleton rows until the schema arrives', async () => {
      let resolve: (value: SchemaTreeData) => void = () => undefined;
      sessions.loadSchema.mockReturnValue(new Promise((done) => (resolve = done)));
      const fixture = await render('s1', '', false);
      expect(section(fixture, 'tables').querySelectorAll('.skeleton-row').length).toBeGreaterThan(
        0,
      );
      expect(headerText(fixture, 'tables')).toBe('Tables');

      resolve(oneSchema);
      await settle(fixture);
      expect(labelsIn(fixture, 'tables')).toContain('users');
    });

    it('explains a failed load in Tables and retries', async () => {
      sessions.loadSchema.mockRejectedValueOnce({ kind: 'connectionLost', message: 'EOF' });
      const fixture = await render();
      const alert = section(fixture, 'tables').querySelector('[role="alert"]');
      expect(text(alert)).toContain('connection to the database was lost');
      expect(text(alert)).not.toContain('EOF');

      section(fixture, 'tables').querySelector<HTMLButtonElement>('.push-button')!.click();
      await settle(fixture);
      expect(labelsIn(fixture, 'tables')).toContain('users');
    });

    it('filters every section and highlights matches', async () => {
      const fixture = await render('s1', 'ord');
      expect(labelsIn(fixture, 'tables')).toEqual(['orders']);
      expect(labelsIn(fixture, 'views')).toEqual(['order_totals']);
      expect(text(rowOf(fixture, 'orders').querySelector('mark'))).toBe('ord');

      fixture.componentRef.setInput('filter', 'late');
      await settle(fixture);
      expect(labelsIn(fixture, 'queries')).toEqual(['Late shipments']);
      // While filtering, each count reads "matches/total", so an empty match never looks like an empty section.
      expect(headerText(fixture, 'queries')).toBe('Queries 1/2');
      expect(header(fixture, 'queries').querySelector('.count')?.getAttribute('aria-label')).toBe(
        '1 of 2',
      );
      expect(headerText(fixture, 'tables')).toMatch(/^Tables 0\/\d+$/);
      expect(text(section(fixture, 'tables'))).toContain('No tables match ‘late’');

      fixture.componentRef.setInput('filter', '');
      await settle(fixture);
      expect(headerText(fixture, 'queries')).toBe('Queries 2');
    });

    it('refreshes the schema and forgets cached columns', async () => {
      const fixture = await render();
      await dblclick(fixture, rowOf(fixture, 'users'));
      section(fixture, 'tables')
        .querySelector<HTMLButtonElement>('[aria-label="Refresh Schema"]')!
        .click();
      await settle(fixture);

      expect(sessions.loadSchema).toHaveBeenCalledTimes(2);
      expect(sessions.loadColumns).toHaveBeenCalledTimes(2);
    });
  });

  describe('native context menus', () => {
    const rightClick = async (fixture: ComponentFixture<unknown>, target: Element) => {
      const event = new MouseEvent('contextmenu', {
        bubbles: true,
        cancelable: true,
        clientX: 30,
        clientY: 50,
      });
      target.dispatchEvent(event);
      await settle(fixture);
      return event;
    };
    const shown = () => nativeMenus.popup.mock.lastCall![0];
    const labels = () => shown().map((item) => (item.kind === 'item' ? item.text : '—'));
    const choose = async (fixture: ComponentFixture<unknown>, text: string) => {
      const chosen = shown().find((item) => item.kind === 'item' && item.text === text);
      if (chosen?.kind === 'item') {
        chosen.choose();
      }
      await settle(fixture);
    };

    it('lists the table actions on a table row and selects it', async () => {
      const fixture = await render();
      const event = await rightClick(fixture, rowOf(fixture, 'orders'));

      expect(event.defaultPrevented).toBe(true);
      expect(nativeMenus.popup.mock.lastCall![1]).toEqual({ x: 30, y: 50 });
      expect(labels()).toEqual([
        'Open',
        'Open Structure',
        'Import Data…',
        'Copy Name',
        'Copy Qualified Name',
        '—',
        'Refresh',
      ]);
      expect(item(fixture, 'orders').getAttribute('aria-selected')).toBe('true');
    });

    it('opens the table menu with ⇧F10 on the focused row', async () => {
      const fixture = await render();
      const key = new KeyboardEvent('keydown', {
        key: 'F10',
        shiftKey: true,
        bubbles: true,
        cancelable: true,
      });
      item(fixture, 'orders').dispatchEvent(key);
      await settle(fixture);

      expect(key.defaultPrevented).toBe(true);
      expect(labels()).toEqual([
        'Open',
        'Open Structure',
        'Import Data…',
        'Copy Name',
        'Copy Qualified Name',
        '—',
        'Refresh',
      ]);
      expect(nativeMenus.popup.mock.lastCall![1]).toEqual({
        x: expect.any(Number),
        y: expect.any(Number),
      });
    });

    it('opens the table, or its structure, from the menu', async () => {
      const fixture = await render();
      const structure: TableSelection[] = [];
      fixture.componentInstance.openStructure.subscribe((table) => structure.push(table));
      await rightClick(fixture, rowOf(fixture, 'orders'));
      await choose(fixture, 'Open');
      await choose(fixture, 'Open Structure');

      const orders = { schema: 'public', table: 'orders', kind: 'table' };
      expect(opened).toEqual([orders]);
      expect(structure).toEqual([orders]);
    });

    it('imports into a table from its menu, and offers no import on a view', async () => {
      const fixture = await render();
      await rightClick(fixture, rowOf(fixture, 'orders'));
      await choose(fixture, 'Import Data…');

      expect(imports.start).toHaveBeenCalledWith('s1', 'public', 'orders', ['users', 'orders']);

      await rightClick(fixture, rowOf(fixture, 'order_totals'));
      expect(labels()).not.toContain('Import Data…');
    });

    it('imports into a new table from the header menu, and into the selected table from its button', async () => {
      const fixture = await render();
      await rightClick(fixture, header(fixture, 'tables'));
      await choose(fixture, 'Import Data…');

      expect(imports.start).toHaveBeenLastCalledWith('s1', 'public', null, ['users', 'orders']);

      rowOf(fixture, 'users').click();
      await settle(fixture);
      section(fixture, 'tables')
        .querySelector<HTMLButtonElement>('[aria-label="Import Data…"]')!
        .click();

      expect(imports.start).toHaveBeenLastCalledWith('s1', 'public', 'users', ['users', 'orders']);
    });

    it('copies the name and the qualified name', async () => {
      const writeText = vi.fn(async () => undefined);
      vi.stubGlobal('navigator', { clipboard: { writeText } });
      try {
        const fixture = await render();
        await rightClick(fixture, rowOf(fixture, 'orders'));
        await choose(fixture, 'Copy Name');
        await choose(fixture, 'Copy Qualified Name');
        expect(writeText.mock.calls).toEqual([['orders'], ['public.orders']]);
      } finally {
        vi.unstubAllGlobals();
      }
    });

    it('refreshes from a table row and from a section header', async () => {
      const fixture = await render();
      await rightClick(fixture, rowOf(fixture, 'orders'));
      await choose(fixture, 'Refresh');
      expect(sessions.loadSchema).toHaveBeenCalledTimes(2);

      const event = await rightClick(fixture, header(fixture, 'tables'));
      expect(event.defaultPrevented).toBe(true);
      // One schema: the header also opens its diagram, since the tree has no schema row.
      expect(labels()).toEqual(['Open Diagram', 'Import Data…', '—', 'Refresh']);
      await choose(fixture, 'Refresh');
      expect(sessions.loadSchema).toHaveBeenCalledTimes(3);
    });

    it('opens the diagram of the only schema from a section header', async () => {
      const fixture = await render();
      const diagrams: string[] = [];
      fixture.componentInstance.openDiagram.subscribe((schema) => diagrams.push(schema));

      await rightClick(fixture, header(fixture, 'tables'));
      await choose(fixture, 'Open Diagram');

      expect(diagrams).toEqual(['public']);
    });

    it("opens the diagram of the selected table's schema from the header button", async () => {
      const fixture = await render();
      const diagrams: string[] = [];
      fixture.componentInstance.openDiagram.subscribe((schema) => diagrams.push(schema));
      const button = (): HTMLButtonElement =>
        section(fixture, 'tables').querySelector<HTMLButtonElement>('[aria-label="Open Diagram"]')!;

      button().click();
      rowOf(fixture, 'orders').click();
      await settle(fixture);
      button().click();

      expect(diagrams).toEqual(['public', 'public']);
    });

    it('opens the first schema with tables from the header button, not an empty one before it', async () => {
      sessions.loadSchema.mockResolvedValue({
        schemas: [{ name: 'abm_horizon', tables: [] }, ...oneSchema.schemas],
      });
      const fixture = await render();
      const diagrams: string[] = [];
      fixture.componentInstance.openDiagram.subscribe((schema) => diagrams.push(schema));

      section(fixture, 'tables')
        .querySelector<HTMLButtonElement>('[aria-label="Open Diagram"]')!
        .click();

      expect(diagrams).toEqual(['public']);
    });

    it('shows no menu on the Queries header', async () => {
      const fixture = await render();
      nativeMenus.popup.mockClear();
      await rightClick(fixture, header(fixture, 'queries'));
      expect(nativeMenus.popup).not.toHaveBeenCalled();
    });
  });

  describe('saved queries', () => {
    const tabs = (): TabsService => TestBed.inject(TabsService);
    const titles = (): string[] =>
      tabs()
        .tabs()
        .map((tab) => tab.title);
    const nameField = (fixture: ComponentFixture<unknown>): HTMLInputElement | null =>
      section(fixture, 'queries').querySelector('input');

    it('opens a query in a tab with its SQL on click, and selects that tab on the next click', async () => {
      const fixture = await render();
      rowOf(fixture, 'Late shipments').click();
      await settle(fixture);

      expect(titles()).toEqual(['Late shipments']);
      const tabId = tabs().activeId()!;
      expect(TestBed.inject(QuerySessionsService).get(tabId)?.script()).toBe(
        "select 'Late shipments'",
      );

      tabs().openQuery({ id: 'other', name: 'Other' });
      rowOf(fixture, 'Late shipments').click();
      await settle(fixture);
      expect(tabs().tabs().length).toBe(2);
      expect(tabs().activeId()).toBe(tabId);
      expect(item(fixture, 'Late shipments').getAttribute('aria-selected')).toBe('true');
    });

    it('creates "Untitled Query" from "+", opens it and starts renaming it', async () => {
      const fixture = await render();
      section(fixture, 'queries')
        .querySelector<HTMLButtonElement>('[aria-label="New Query"]')!
        .click();
      await settle(fixture);

      expect(savedIpc.save).toHaveBeenCalledWith({
        connectionId: 'c1',
        name: 'Untitled Query',
        sql: '',
        folderId: null,
      });
      expect(titles()).toEqual(['Untitled Query']);
      await vi.waitFor(() => {
        fixture.detectChanges();
        expect(nameField(fixture)).not.toBeNull();
      });
      const field = nameField(fixture)!;
      expect(field.value).toBe('Untitled Query');
      expect(document.activeElement).toBe(field);

      field.value = 'Refund audit';
      await press(fixture, 'Enter', field);

      expect(savedIpc.rename).toHaveBeenCalledWith('c1', 'q3', 'Refund audit');
      expect(labelsIn(fixture, 'queries')).toEqual([
        'Refund audit',
        'Top customers',
        'Late shipments',
      ]);
      expect(titles()).toEqual(['Refund audit']);
      expect(nameField(fixture)).toBeNull();
    });

    it('renames inline on double-click, and Esc keeps the old name', async () => {
      const fixture = await render();
      await dblclick(fixture, rowOf(fixture, 'Top customers'));
      const field = nameField(fixture)!;
      field.value = 'Something else';
      await press(fixture, 'Escape', field);

      expect(savedIpc.rename).not.toHaveBeenCalled();
      expect(labelsIn(fixture, 'queries')).toContain('Top customers');
    });

    it('renames inline on Enter and retitles its open tab', async () => {
      const fixture = await render();
      rowOf(fixture, 'Top customers').click();
      await settle(fixture);
      item(fixture, 'Top customers').focus();
      await press(fixture, 'Enter', item(fixture, 'Top customers'));

      const field = nameField(fixture)!;
      field.value = 'Best customers';
      field.dispatchEvent(new Event('blur'));
      await settle(fixture);

      expect(savedIpc.rename).toHaveBeenCalledWith('c1', 'q2', 'Best customers');
      expect(titles()).toEqual(['Best customers']);
    });

    /** The items of ours in the last native menu shown. */
    const menuItems = () =>
      nativeMenus.popup.mock.lastCall![0].flatMap((item) => (item.kind === 'item' ? [item] : []));

    async function chooseFromMenu(
      fixture: ComponentFixture<unknown>,
      queryName: string,
      itemText: string,
    ): Promise<void> {
      rowOf(fixture, queryName)
        .querySelector<HTMLButtonElement>(`button[aria-label="More actions for ${queryName}"]`)!
        .click();
      await settle(fixture);
      menuItems()
        .find((item) => item.text === itemText)!
        .choose();
      await settle(fixture);
    }

    it('lists Rename, Duplicate, Copy SQL, Move to Folder and Delete in the native … menu, also on right-click', async () => {
      const fixture = await render();
      rowOf(fixture, 'Late shipments')
        .querySelector<HTMLButtonElement>('button[aria-label="More actions for Late shipments"]')!
        .click();
      await settle(fixture);

      const shown = nativeMenus.popup.mock.lastCall![0];
      expect(
        shown.map((item) => (item.kind === 'item' || item.kind === 'submenu' ? item.text : '—')),
      ).toEqual([
        'Rename',
        'Duplicate',
        'Copy SQL',
        '—',
        'Move to Folder',
        '—',
        'Move Up',
        'Move Down',
        '—',
        'Delete…',
      ]);

      const event = new MouseEvent('contextmenu', {
        bubbles: true,
        cancelable: true,
        clientX: 40,
        clientY: 90,
      });
      rowOf(fixture, 'Late shipments').dispatchEvent(event);
      await settle(fixture);
      expect(event.defaultPrevented).toBe(true);
      expect(nativeMenus.popup.mock.lastCall![1]).toEqual({ x: 40, y: 90 });
    });

    it('renames inline from the … menu', async () => {
      const fixture = await render();
      await chooseFromMenu(fixture, 'Late shipments', 'Rename');
      expect(nameField(fixture)).not.toBeNull();
    });

    it('duplicates from the … menu', async () => {
      const fixture = await render();
      await chooseFromMenu(fixture, 'Late shipments', 'Duplicate');
      expect(savedIpc.save).toHaveBeenCalledWith(
        expect.objectContaining({ connectionId: 'c1', name: 'Late shipments copy' }),
      );
    });

    it('asks in a sheet before deleting, from the … menu or ⌫', async () => {
      const fixture = await render();
      await chooseFromMenu(fixture, 'Late shipments', 'Delete…');
      const sheet = root(fixture).querySelector('ox-confirm-sheet');
      expect(text(sheet)).toContain('Delete “Late shipments”?');
      expect(savedIpc.delete).not.toHaveBeenCalled();

      [...sheet!.querySelectorAll('button')].find((b) => text(b) === 'Cancel')!.click();
      await settle(fixture);
      expect(root(fixture).querySelector('ox-confirm-sheet')).toBeNull();

      item(fixture, 'Late shipments').focus();
      await press(fixture, 'Backspace', item(fixture, 'Late shipments'));
      const again = root(fixture).querySelector('ox-confirm-sheet')!;
      [...again.querySelectorAll('button')].find((b) => text(b) === 'Delete')!.click();
      await settle(fixture);

      expect(savedIpc.delete).toHaveBeenCalledWith('c1', 'q1');
      expect(labelsIn(fixture, 'queries')).toEqual(['Top customers']);
      expect(root(fixture).querySelector('ox-confirm-sheet')).toBeNull();
    });

    describe('folders', () => {
      const folderRow = (fixture: ComponentFixture<unknown>, name: string): HTMLElement =>
        [...section(fixture, 'queries').querySelectorAll<HTMLElement>('.folder-row')].find(
          (row) => text(row.querySelector('.label')) === name,
        )!;
      const inFolder = (fixture: ComponentFixture<unknown>, name: string): string[] =>
        [...folderRow(fixture, name).parentElement!.querySelectorAll('[role="group"] .label')].map(
          text,
        );

      it('lists folders by name before the loose queries, each with its queries and count', async () => {
        savedIpc.folders = [
          { id: 'f2', name: 'Reports', collapsed: false },
          { id: 'f1', name: 'Fixes', collapsed: false },
        ];
        savedIpc.stored = [
          { ...query('q1', 'Late shipments'), folderId: 'f2' },
          query('q2', 'Top customers'),
        ];
        const fixture = await render();

        expect(labelsIn(fixture, 'queries')).toEqual([
          'Fixes',
          'Reports',
          'Late shipments',
          'Top customers',
        ]);
        expect(inFolder(fixture, 'Reports')).toEqual(['Late shipments']);
        expect(text(folderRow(fixture, 'Reports').querySelector('.count'))).toBe('1');
      });

      it('creates "New Folder" from the header and renames it inline', async () => {
        const fixture = await render();
        section(fixture, 'queries')
          .querySelector<HTMLButtonElement>('[aria-label="New Folder"]')!
          .click();
        await settle(fixture);

        expect(savedIpc.createFolder).toHaveBeenCalledWith('c1', 'New Folder');
        const field = nameField(fixture)!;
        expect(field.value).toBe('New Folder');
        field.value = 'Reports';
        await press(fixture, 'Enter', field);

        expect(savedIpc.renameFolder).toHaveBeenCalledWith('c1', 'f1', 'Reports');
        expect(labelsIn(fixture, 'queries')[0]).toBe('Reports');
      });

      it('moves a query into a folder from its … menu, and back out', async () => {
        savedIpc.folders = [{ id: 'f1', name: 'Reports', collapsed: false }];
        const fixture = await render();
        rowOf(fixture, 'Late shipments')
          .querySelector<HTMLButtonElement>('button[aria-label="More actions for Late shipments"]')!
          .click();
        await settle(fixture);
        const moveTo = nativeMenus.popup.mock.lastCall![0].find(
          (entry) => entry.kind === 'submenu',
        );
        const reports = moveTo?.kind === 'submenu' ? moveTo.items[0] : undefined;
        if (reports?.kind === 'item') {
          reports.choose();
        }
        await settle(fixture);

        expect(savedIpc.move).toHaveBeenCalledWith('c1', 'q1', 'f1');
        expect(inFolder(fixture, 'Reports')).toEqual(['Late shipments']);

        await chooseFromMenu(fixture, 'Late shipments', 'Remove from Folder');
        expect(savedIpc.move).toHaveBeenLastCalledWith('c1', 'q1', null);
        expect(inFolder(fixture, 'Reports')).toEqual([]);
      });

      const arranged = (): void => {
        savedIpc.folders = [{ id: 'f1', name: 'Reports', collapsed: false }];
        savedIpc.stored = [
          { ...query('q1', 'Late shipments'), folderId: 'f1' },
          query('q2', 'Top customers'),
          { ...query('q3', 'Refunds'), folderId: 'f1' },
        ];
        savedIpc.order = ['q2', 'f1', 'q1', 'q3'];
      };

      it('lists folders and queries in the saved order, moving them with ⌃⇧↑/↓', async () => {
        arranged();
        const fixture = await render();
        const labels = (): string[] => labelsIn(fixture, 'queries');
        expect(labels()).toEqual(['Top customers', 'Reports', 'Late shipments', 'Refunds']);

        const step = async (name: string, key: string): Promise<void> => {
          item(fixture, name).dispatchEvent(
            new KeyboardEvent('keydown', { key, ctrlKey: true, shiftKey: true, bubbles: true }),
          );
          await settle(fixture);
        };
        await step('Refunds', 'ArrowUp');
        expect(labels()).toEqual(['Top customers', 'Reports', 'Refunds', 'Late shipments']);
        await step('Reports', 'ArrowUp');
        expect(labels()).toEqual(['Reports', 'Refunds', 'Late shipments', 'Top customers']);
        expect(savedIpc.saveOrder).toHaveBeenLastCalledWith('c1', ['f1', 'q3', 'q1', 'q2']);
        expect(savedIpc.move).not.toHaveBeenCalled();
      });

      it('puts a query at the end of a folder from its menu, and right after it when removed', async () => {
        arranged();
        const fixture = await render();
        await chooseFromMenu(fixture, 'Late shipments', 'Remove from Folder');
        expect(savedIpc.saveOrder).toHaveBeenLastCalledWith('c1', ['q2', 'f1', 'q3', 'q1']);

        rowOf(fixture, 'Top customers').querySelector<HTMLButtonElement>('button')!.click();
        await settle(fixture);
        const moveTo = nativeMenus.popup.mock.lastCall![0].find(
          (entry) => entry.kind === 'submenu',
        );
        const reports = moveTo?.kind === 'submenu' ? moveTo.items[0] : undefined;
        if (reports?.kind === 'item') {
          reports.choose();
        }
        await settle(fixture);
        expect(inFolder(fixture, 'Reports')).toEqual(['Refunds', 'Top customers']);
      });

      it('goes back to the old order and says so when it cannot be saved', async () => {
        arranged();
        savedIpc.saveOrder.mockRejectedValueOnce({ kind: 'savedQueriesIo' });
        const fixture = await render();
        await chooseFromMenu(fixture, 'Top customers', 'Move Down');

        expect(labelsIn(fixture, 'queries')[0]).toBe('Top customers');
        expect(section(fixture, 'queries').querySelector('[role="alert"]')).not.toBeNull();
      });

      it('sorts with the folders first, keeping the own order for later', async () => {
        arranged();
        const fixture = await render();
        TestBed.inject(SavedQueriesService).setSort('name');
        await settle(fixture);
        expect(labelsIn(fixture, 'queries')).toEqual([
          'Reports',
          'Late shipments',
          'Refunds',
          'Top customers',
        ]);
        await chooseFromMenu(fixture, 'Refunds', 'Remove from Folder');
        expect(savedIpc.move).toHaveBeenCalledWith('c1', 'q3', null);
        expect(savedIpc.saveOrder).not.toHaveBeenCalled();
        expect(menuItems().map((entry) => entry.text)).not.toContain('Move Up');

        TestBed.inject(SavedQueriesService).setSort('manual');
        await settle(fixture);
        expect(labelsIn(fixture, 'queries')[0]).toBe('Top customers');
      });

      it('folds a folder on click and remembers it', async () => {
        savedIpc.folders = [{ id: 'f1', name: 'Reports', collapsed: false }];
        savedIpc.stored = [{ ...query('q1', 'Late shipments'), folderId: 'f1' }];
        const fixture = await render();
        folderRow(fixture, 'Reports').click();
        await settle(fixture);

        expect(savedIpc.setFolderCollapsed).toHaveBeenCalledWith('c1', 'f1', true);
        expect(inFolder(fixture, 'Reports')).toEqual([]);
      });

      it('opens folders with matches while searching, and hides the others', async () => {
        savedIpc.folders = [
          { id: 'f1', name: 'Reports', collapsed: true },
          { id: 'f2', name: 'Empty', collapsed: false },
        ];
        savedIpc.stored = [
          { ...query('q1', 'Late shipments'), folderId: 'f1' },
          query('q2', 'Top customers'),
        ];
        const fixture = await render('s1', 'late');

        expect(labelsIn(fixture, 'queries')).toEqual(['Reports', 'Late shipments']);
      });

      it('creates a query inside a folder from its menu', async () => {
        savedIpc.folders = [{ id: 'f1', name: 'Reports', collapsed: true }];
        const fixture = await render();
        folderRow(fixture, 'Reports').dispatchEvent(
          new MouseEvent('contextmenu', { bubbles: true, cancelable: true }),
        );
        await settle(fixture);
        menuItems()
          .find((entry) => entry.text === 'New Query')!
          .choose();
        await settle(fixture);

        expect(savedIpc.setFolderCollapsed).toHaveBeenCalledWith('c1', 'f1', false);
        expect(savedIpc.save).toHaveBeenCalledWith(
          expect.objectContaining({ name: 'Untitled Query', folderId: 'f1' }),
        );
        await vi.waitFor(() => {
          fixture.detectChanges();
          expect(nameField(fixture)?.value).toBe('Untitled Query');
        });
      });

      it('deletes an empty folder at once, and asks first when it holds queries, keeping them', async () => {
        savedIpc.folders = [
          { id: 'f1', name: 'Reports', collapsed: false },
          { id: 'f2', name: 'Empty', collapsed: false },
        ];
        savedIpc.stored = [{ ...query('q1', 'Late shipments'), folderId: 'f1' }];
        const fixture = await render();
        const deleteFrom = async (name: string, itemText: string): Promise<void> => {
          folderRow(fixture, name).dispatchEvent(
            new MouseEvent('contextmenu', { bubbles: true, cancelable: true }),
          );
          await settle(fixture);
          menuItems()
            .find((entry) => entry.text === itemText)!
            .choose();
          await settle(fixture);
        };

        await deleteFrom('Empty', 'Delete Folder');
        expect(savedIpc.deleteFolder).toHaveBeenCalledWith('c1', 'f2');
        expect(root(fixture).querySelector('ox-confirm-sheet')).toBeNull();

        await deleteFrom('Reports', 'Delete Folder…');
        const sheet = root(fixture).querySelector('ox-confirm-sheet')!;
        expect(text(sheet)).toContain('Its queries are not deleted');
        [...sheet.querySelectorAll('button')].find((b) => text(b) === 'Delete Folder')!.click();
        await settle(fixture);

        expect(savedIpc.deleteFolder).toHaveBeenLastCalledWith('c1', 'f1');
        expect(labelsIn(fixture, 'queries')).toEqual(['Late shipments']);
        expect(savedIpc.delete).not.toHaveBeenCalled();
      });
    });
  });
});
