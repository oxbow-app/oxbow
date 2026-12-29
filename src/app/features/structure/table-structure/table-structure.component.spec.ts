import { signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { TableStructure as StructureData } from '@structure/ipc/table-structure';
import { StructureIpcService } from '@structure/ipc/structure-ipc.service';
import { TableTab } from '@tabs/models/workspace-tab';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { TableViewsService } from '@structure/table-views.service';
import tableStructureFixture from '@core/ipc/testing/fixtures/table-structure.json';
import { TableStructureComponent } from './table-structure.component';

const [orders, , view] = tableStructureFixture as StructureData[];

class FakeStructureIpc {
  loadTableStructure =
    vi.fn<(sessionId: string, schema: string, table: string) => Promise<StructureData>>();
}

describe('TableStructureComponent', () => {
  let ipc: FakeStructureIpc;
  let tabs: TabsService;

  beforeEach(() => {
    ipc = new FakeStructureIpc();
    TestBed.configureTestingModule({
      providers: [
        { provide: StructureIpcService, useValue: ipc },
        {
          provide: SessionStateService,
          useValue: { sessionId: signal('s1'), connection: signal({ engine: 'postgres' }) },
        },
      ],
    });
    tabs = TestBed.inject(TabsService);
  });

  async function render(table: string): Promise<ComponentFixture<TableStructureComponent>> {
    const tab: TableTab = tabs.openTable({ schema: 'public', table });
    const fixture = TestBed.createComponent(TableStructureComponent);
    fixture.componentRef.setInput('tab', tab);
    await settle(fixture);
    return fixture;
  }

  async function settle(fixture: ComponentFixture<unknown>): Promise<void> {
    for (let pass = 0; pass < 4; pass++) {
      fixture.detectChanges();
      await fixture.whenStable();
    }
  }

  const text = (fixture: ComponentFixture<unknown>, selector: string): string[] =>
    [...(fixture.nativeElement as HTMLElement).querySelectorAll(selector)].map((element) =>
      (element.textContent ?? '').replace(/\s+/g, ' ').trim(),
    );

  /** Each row's non-empty cells, joined with a space. */
  const rows = (fixture: ComponentFixture<unknown>, selector: string): string[] =>
    [...(fixture.nativeElement as HTMLElement).querySelectorAll(`${selector} tbody tr`)].map(
      (row) =>
        [...row.querySelectorAll('td')]
          .map((cell) => (cell.textContent ?? '').replace(/\s+/g, ' ').trim())
          .filter((cell) => cell !== '')
          .join(' '),
    );

  it('loads the tab table from the active session', async () => {
    ipc.loadTableStructure.mockResolvedValue(orders);

    await render('orders');

    expect(ipc.loadTableStructure).toHaveBeenCalledWith('s1', 'public', 'orders');
  });

  it('loads once while other tabs open and close, and again on Refresh', async () => {
    ipc.loadTableStructure.mockResolvedValue(orders);
    const fixture = await render('orders');
    const id = tabs.activeId() ?? '';

    const other = tabs.openTable({ schema: 'public', table: 'customers' });
    await settle(fixture);
    tabs.close(other.id);
    await settle(fixture);
    expect(ipc.loadTableStructure).toHaveBeenCalledTimes(1);

    TestBed.inject(TableViewsService).reload(id);
    await settle(fixture);
    expect(ipc.loadTableStructure).toHaveBeenCalledTimes(2);
  });

  it('shows every table section with its count', async () => {
    ipc.loadTableStructure.mockResolvedValue(orders);

    const fixture = await render('orders');

    expect(text(fixture, 'app-structure-section h2')).toEqual([
      'Columns',
      'Foreign Keys',
      'Referenced By',
      'Indexes',
      'Checks',
      'Triggers',
      'DDL',
    ]);
    expect(text(fixture, 'app-structure-section .count')).toEqual(['6', '1', '1', '3', '1', '1']);
  });

  it('lists columns with type, default and how they are generated', async () => {
    ipc.loadTableStructure.mockResolvedValue(orders);

    const fixture = await render('orders');

    const columns = rows(fixture, 'app-columns-table');
    expect(columns[1]).toBe('id bigint NOT NULL — IDENTITY BY DEFAULT');
    expect(columns[2]).toBe("code character varying(40) NOT NULL 'new'::character varying");
    expect(columns[4]).toBe('total numeric(12,2) — GENERATED (price * 2::numeric) STORED');
    expect(
      fixture.nativeElement.querySelectorAll('app-columns-table [aria-label="Primary key"]'),
    ).toHaveLength(2);
  });

  it('lists only check constraints, since the key and uniques are in Indexes', async () => {
    ipc.loadTableStructure.mockResolvedValue(orders);

    const fixture = await render('orders');

    expect(rows(fixture, 'app-constraints-table')).toEqual([
      'orders_price_check price > 0::numeric',
    ]);
  });

  it('starts with the DDL folded and folds a section from its heading', async () => {
    ipc.loadTableStructure.mockResolvedValue(orders);
    const fixture = await render('orders');
    const toggle = (heading: string): HTMLButtonElement =>
      [...fixture.nativeElement.querySelectorAll('app-structure-section .toggle')].find(
        (button) => (button as HTMLElement).textContent?.trim() === heading,
      ) as HTMLButtonElement;
    const body = (heading: string): HTMLElement =>
      document.getElementById(toggle(heading).getAttribute('aria-controls')!)!;

    expect(toggle('DDL').getAttribute('aria-expanded')).toBe('false');
    expect(body('DDL').hidden).toBe(true);
    expect(body('Indexes').hidden).toBe(false);

    toggle('Indexes').click();
    await fixture.whenStable();

    expect(toggle('Indexes').getAttribute('aria-expanded')).toBe('false');
    expect(body('Indexes').hidden).toBe(true);
  });

  it('opens the referenced table from a foreign key', async () => {
    ipc.loadTableStructure.mockResolvedValue(orders);
    const fixture = await render('orders');

    const link = [...fixture.nativeElement.querySelectorAll('app-keys-table button.link')].find(
      (button) => (button as HTMLElement).textContent?.trim() === 'tenants',
    ) as HTMLButtonElement;
    link.click();

    expect(tabs.active()).toMatchObject({
      kind: 'table',
      table: { schema: 'public', table: 'tenants' },
    });
  });

  it('opens the referencing table from Referenced By', async () => {
    ipc.loadTableStructure.mockResolvedValue(orders);
    const fixture = await render('orders');

    const link = [...fixture.nativeElement.querySelectorAll('app-keys-table button.link')].find(
      (button) => (button as HTMLElement).textContent?.trim() === 'order_lines',
    ) as HTMLButtonElement;
    link.click();

    expect(tabs.active()).toMatchObject({ table: { schema: 'public', table: 'order_lines' } });
  });

  it('shows a view as its columns, definition and DDL', async () => {
    ipc.loadTableStructure.mockResolvedValue(view);

    const fixture = await render('open_orders');

    expect(text(fixture, 'app-structure-section h2')).toEqual([
      'Columns',
      'Definition',
      'Triggers',
      'DDL',
    ]);
  });

  it('leaves out Extra, Comment and Condition when no row has one', async () => {
    ipc.loadTableStructure.mockResolvedValue({
      ...orders,
      columns: orders.columns.map((column) => ({
        ...column,
        identity: null,
        generated: null,
        onUpdate: null,
        comment: null,
      })),
      indexes: orders.indexes.map((index) => ({ ...index, predicate: null })),
    });

    const fixture = await render('orders');
    const headings = (selector: string): string[] =>
      text(fixture, `${selector} th`).filter((heading) => heading !== '');

    expect(headings('app-columns-table')).toEqual(['Name', 'Type', 'Null', 'Default']);
    expect(headings('app-indexes-table')).toEqual(['Name', 'Columns', 'Unique', 'Method']);
  });

  it('says a section is empty instead of showing an empty table', async () => {
    ipc.loadTableStructure.mockResolvedValue({ ...orders, referencedBy: [] });

    const fixture = await render('orders');

    expect(text(fixture, 'app-structure-section .empty')).toEqual([
      'No foreign keys point to this table.',
    ]);
  });

  it('shows why loading failed and loads again on Try Again', async () => {
    const error: IpcError = {
      kind: 'query',
      message: 'public.orders does not exist',
      code: '42P01',
    };
    ipc.loadTableStructure.mockRejectedValueOnce(error).mockResolvedValue(orders);
    const fixture = await render('orders');

    expect(text(fixture, 'ox-error-message .title')).toEqual([
      'The server couldn’t run the statement.',
    ]);
    expect(text(fixture, 'ox-error-message .detail')).toEqual(['public.orders does not exist']);
    const retry = [...fixture.nativeElement.querySelectorAll('button')].find(
      (button) => (button as HTMLElement).textContent?.trim() === 'Try Again',
    ) as HTMLButtonElement;
    retry.click();
    await settle(fixture);

    expect(ipc.loadTableStructure).toHaveBeenCalledTimes(2);
    expect(text(fixture, 'app-structure-section h2')[0]).toBe('Columns');
  });

  it('loads again when the tab is refreshed', async () => {
    ipc.loadTableStructure.mockResolvedValue(orders);
    const fixture = await render('orders');

    TestBed.inject(TableViewsService).reload(tabs.activeId() ?? '');
    await settle(fixture);

    expect(ipc.loadTableStructure).toHaveBeenCalledTimes(2);
  });
});
