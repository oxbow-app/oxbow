import { signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { Channel, InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { FoundRowsService } from '@data-search/found-rows.service';
import { SearchEvent } from '@data-search/ipc/search-event';
import { SearchSummary } from '@data-search/ipc/search-summary';
import { SchemaCatalogService } from '@schema/names/schema-catalog.service';
import { SessionStateService } from '@session/session-state.service';
import { DataSearchTabComponent } from './data-search-tab.component';

const tree: SchemaTree = {
  schemas: [
    {
      name: 'public',
      tables: [
        { name: 'customers', kind: 'table' },
        { name: 'orders', kind: 'table' },
        { name: 'totals', kind: 'view' },
      ],
    },
    { name: 'audit', tables: [{ name: 'customer_log', kind: 'table' }] },
  ],
};

const customers = { schema: 'public', table: 'customers' };

describe('DataSearchTabComponent', () => {
  let fixture: ComponentFixture<DataSearchTabComponent>;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let search: (args: InvokeArgs | undefined) => unknown;
  const open = vi.fn();

  const text = (): string => fixture.nativeElement.textContent ?? '';
  const element = <T extends Element>(selector: string): T => {
    const found = fixture.nativeElement.querySelector(selector);
    if (!found) throw new Error(`no ${selector}`);
    return found;
  };
  const button = (label: string): HTMLButtonElement => {
    const found = [...fixture.nativeElement.querySelectorAll('button')].find(
      (candidate: HTMLButtonElement) => candidate.textContent?.trim() === label,
    );
    if (!found) throw new Error(`no button "${label}"`);
    return found;
  };
  const type = (selector: string, value: string): void => {
    const input = element<HTMLInputElement>(selector);
    input.value = value;
    input.dispatchEvent(new Event('input'));
  };
  const settle = async (): Promise<void> => {
    for (let pass = 0; pass < 4; pass++) {
      fixture.detectChanges();
      await fixture.whenStable();
    }
    fixture.detectChanges();
  };
  const searchArgs = (): Record<string, unknown> | undefined =>
    calls.find((call) => call.cmd === 'search_data')?.args as Record<string, unknown>;
  /** Sends events through the channel of the search that started, then lets it end with `summary`. */
  const answer = (events: SearchEvent[], summary: SearchSummary) => {
    search = (args) => {
      const channel = (args as { onEvent: Channel<SearchEvent> }).onEvent;
      events.forEach((event) => channel.onmessage(event));
      return summary;
    };
  };

  async function render(engine: EngineKind = 'postgres'): Promise<void> {
    calls = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return cmd === 'search_data' ? search(args) : undefined;
    });
    TestBed.configureTestingModule({
      providers: [
        {
          provide: SessionStateService,
          useValue: { sessionId: signal('s1'), connection: signal({ engine }) },
        },
        { provide: SchemaCatalogService, useValue: { schemaTree: signal(tree) } },
        { provide: FoundRowsService, useValue: { open } },
      ],
    });
    fixture = TestBed.createComponent(DataSearchTabComponent);
    await settle();
  }

  beforeEach(() => {
    open.mockClear();
    answer([], { searched: 0, matched: 0, stopped: false });
  });

  afterEach(() => clearMocks());

  it('asks for a value instead of searching without one', async () => {
    await render();
    button('Search').click();
    await settle();

    expect(text()).toContain('Enter a value to search for.');
    expect(searchArgs()).toBeUndefined();
  });

  it('searches the tables of the scope, without views, on the window’s session', async () => {
    await render();
    type('#data-search-value', 'ann');
    type('#data-search-tables', 'customer');
    await settle();

    expect(text()).toContain('2 tables');
    button('Search').click();
    await settle();

    expect(searchArgs()).toMatchObject({
      sessionId: 's1',
      request: {
        value: 'ann',
        mode: 'contains',
        numbers: false,
        uuids: true,
        tableTimeoutSeconds: 10,
        tables: [customers, { schema: 'audit', table: 'customer_log' }],
      },
    });
  });

  it('refuses a scope without tables', async () => {
    await render();
    type('#data-search-value', 'ann');
    type('#data-search-tables', 'nothing');
    button('Search').click();
    await settle();

    expect(text()).toContain('No table matches this name in the chosen schema.');
    expect(searchArgs()).toBeUndefined();
  });

  it('lists the tables found and opens one filtered to its rows', async () => {
    const filter = `"name" ILIKE '%ann%' ESCAPE '!'`;
    answer(
      [
        { kind: 'searching', table: customers, index: 0, total: 3 },
        { kind: 'matched', table: customers, rows: 1000, more: true, filter },
        {
          kind: 'skipped',
          table: { schema: 'public', table: 'orders' },
          reason: { kind: 'timedOut', seconds: 10 },
        },
      ],
      { searched: 2, matched: 1, stopped: false },
    );
    await render();
    type('#data-search-value', 'ann');
    button('Search').click();
    await settle();

    expect(text()).toContain('1,000+ rows');
    expect(text()).toContain('Took longer than 10 seconds.');
    expect(text()).toContain('Found in 1 table, searched 2 tables.');
    element<HTMLButtonElement>('.match').click();
    expect(open).toHaveBeenCalledWith({ table: customers, rows: 1000, more: true, filter });
  });

  it('shows the table being searched and stops the search it started', async () => {
    let send: ((event: SearchEvent) => void) | undefined;
    search = (args) => {
      send = (event) => (args as { onEvent: Channel<SearchEvent> }).onEvent.onmessage(event);
      return new Promise(() => undefined);
    };
    await render();
    type('#data-search-value', 'ann');
    button('Search').click();
    await settle();
    send?.({ kind: 'searching', table: customers, index: 1, total: 3 });
    await settle();

    expect(text()).toContain('Searching customers (2 of 3)…');
    button('Stop').click();
    await settle();
    expect(calls).toContainEqual({
      cmd: 'stop_data_search',
      args: { searchId: searchArgs()?.['searchId'] },
    });
    expect(text()).toContain('Stopping…');
  });

  it('explains why UUIDs need no switch where the engine keeps them as text', async () => {
    await render('sqlite');

    expect(text()).not.toContain('UUID Columns');
    expect(text()).toContain('This engine keeps UUIDs in text columns');
  });
});
