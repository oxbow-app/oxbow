import { Component, signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { HistoryEntry } from '@history/ipc/history-entry';
import { HistoryPanelComponent } from './history-panel.component';

const NOW = Date.now();

const entry = (
  sql: string,
  connectionId: string,
  overrides: Partial<HistoryEntry> = {},
): HistoryEntry => ({
  sql,
  connectionId,
  executedAtMs: NOW - 5 * 60_000,
  durationMs: 12,
  rows: 3,
  error: null,
  ...overrides,
});

const connection = (id: string, name: string): ConnectionConfig => ({
  id,
  name,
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
});

/** Newest first, like the backend. */
const ALL: HistoryEntry[] = [
  entry('select * from other_things', 'b'),
  entry('select * from orders', 'a'),
  entry('select * from missing', 'a', { rows: null, error: 'relation "missing" does not exist' }),
  entry('select 1', 'a'),
];

@Component({
  imports: [HistoryPanelComponent],
  template: `<app-history-panel
    [connectionId]="connectionId()"
    (insert)="inserted.push($event)"
    (run)="ran.push($event)"
    (clearRequested)="clears = clears + 1"
  />`,
})
class Host {
  readonly connectionId = signal<string | null>('a');
  readonly inserted: string[] = [];
  readonly ran: string[] = [];
  clears = 0;
}

describe('HistoryPanelComponent', () => {
  let fixture: ComponentFixture<Host>;
  let host: Host;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let fail: boolean;

  const el = (): HTMLElement => fixture.nativeElement;
  const rows = (): HTMLButtonElement[] => Array.from(el().querySelectorAll('.entry'));
  const headings = (): string[] =>
    Array.from(el().querySelectorAll('.heading'), (h) => h.textContent!.trim());

  async function settle(): Promise<void> {
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(el().querySelector('.state')?.textContent ?? '').not.toContain('Loading');
    });
  }

  beforeEach(() => {
    calls = [];
    fail = false;
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'list_connections') {
        return [connection('a', 'Local Postgres'), connection('b', 'Staging')];
      }
      if (cmd !== 'list_history') {
        return null;
      }
      if (fail) {
        throw { kind: 'historyIo' };
      }
      const { connectionId, search, limit } = args as {
        connectionId: string | null;
        search: string | null;
        limit: number;
      };
      return ALL.filter((e) => connectionId === null || e.connectionId === connectionId)
        .filter((e) => search === null || e.sql.includes(search))
        .slice(0, limit);
    });
    fixture = TestBed.createComponent(Host);
    host = fixture.componentInstance;
  });

  afterEach(() => clearMocks());

  it("lists the connection's statements first and the other connections' below, with their names", async () => {
    await settle();

    expect(headings()).toEqual(['This connection', 'Other connections']);
    expect(rows().map((row) => row.querySelector('.sql')!.textContent)).toEqual([
      'select * from orders',
      'select * from missing',
      'select 1',
      'select * from other_things',
    ]);
    expect(rows()[3].querySelector('.connection')?.textContent).toBe('Staging');
    expect(rows()[0].querySelector('.connection')).toBeNull();
  });

  it('shows when it ran, how long it took and its rows, and marks a failure', async () => {
    await settle();

    expect(rows()[0].querySelector('.meta')!.textContent).toContain('5 min ago');
    expect(rows()[0].querySelector('.meta')!.textContent).toContain('12 ms · 3 rows');
    expect(rows()[0].querySelector('.success')).not.toBeNull();
    expect(rows()[1].querySelector('.danger')).not.toBeNull();
    expect(rows()[1].title).toBe('relation "missing" does not exist');
  });

  it('shows no headings when only one group has entries', async () => {
    host.connectionId.set(null);
    await settle();

    expect(headings()).toEqual([]);
    expect(rows()).toHaveLength(4);
  });

  it('searches through the backend', async () => {
    await settle();
    const input = el().querySelector<HTMLInputElement>('input')!;

    input.value = 'orders';
    input.dispatchEvent(new Event('input'));
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(rows()).toHaveLength(1);
    });

    expect(calls.filter((c) => c.cmd === 'list_history').at(-1)!.args).toMatchObject({
      search: 'orders',
    });
    expect(headings()).toEqual([]);
  });

  it('says so when nothing matches, and when the history is empty', async () => {
    mockIPC((cmd) => (cmd === 'list_connections' ? [] : []));
    fixture = TestBed.createComponent(Host);
    await settle();

    expect(el().querySelector('.state')!.textContent).toContain(
      'Statements you run will appear here',
    );
  });

  it('shows the error when the history cannot be read', async () => {
    fail = true;
    fixture = TestBed.createComponent(Host);
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(el().querySelector('ox-error-message')?.textContent).toContain('query history');
    });
  });

  it('inserts on a single click, after waiting for a possible double-click', async () => {
    await settle();

    rows()[0].dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }));
    expect(host.inserted).toEqual([]);

    await vi.waitFor(() => expect(host.inserted).toEqual(['select * from orders']));
    expect(host.ran).toEqual([]);
  });

  it('runs on a double-click and does not insert', async () => {
    await settle();
    const row = rows()[2];

    row.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }));
    row.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 2 }));
    row.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, detail: 2 }));
    await new Promise((resolve) => setTimeout(resolve, 350));

    expect(host.ran).toEqual(['select 1']);
    expect(host.inserted).toEqual([]);
  });

  it('inserts at once on Enter and runs on ⌘↵', async () => {
    await settle();

    rows()[0].dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 0 }));
    rows()[1].dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Enter', metaKey: true, bubbles: true }),
    );

    expect(host.inserted).toEqual(['select * from orders']);
    expect(host.ran).toEqual(['select * from missing']);
  });

  it('moves between entries with the arrow keys', async () => {
    await settle();
    document.body.append(el());
    const input = el().querySelector<HTMLInputElement>('input')!;
    input.focus();

    const press = (target: Element, key: string) =>
      target.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
    press(input, 'ArrowDown');
    expect(document.activeElement).toBe(rows()[0]);
    press(rows()[0], 'ArrowDown');
    expect(document.activeElement).toBe(rows()[1]);
    press(rows()[1], 'ArrowUp');
    press(rows()[0], 'ArrowUp');
    expect(document.activeElement).toBe(input);
  });

  it('deletes one entry with its button, and the focused one with Delete', async () => {
    await settle();
    document.body.append(el());
    const sqlOf = () => rows().map((row) => row.querySelector('.sql')!.textContent);

    el().querySelectorAll<HTMLButtonElement>('button[aria-label="Delete from History"]')[1].click();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(sqlOf()).not.toContain('select * from missing');
    });

    rows()[0].focus();
    rows()[0].dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true }));
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(sqlOf()).toEqual(['select 1', 'select * from other_things']);
    });
    const deleted = calls.filter((c) => c.cmd === 'delete_history_entry').map((c) => c.args);
    expect(deleted).toEqual([{ entry: ALL[2] }, { entry: ALL[1] }]);
    await vi.waitFor(() => expect(document.activeElement).toBe(rows()[0]));
    el().remove();
  });

  it('asks the parent to confirm before clearing', async () => {
    await settle();

    Array.from(el().querySelectorAll('button'))
      .find((b) => b.textContent!.includes('Clear'))!
      .click();

    expect(host.clears).toBe(1);
    expect(calls.some((c) => c.cmd === 'clear_history')).toBe(false);
  });
});
