import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { OpenTabs } from '@open-tabs/ipc/open-tabs';
import { SavedQuery } from '@queries/ipc/saved-query';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { QuerySessionsService } from '@query-tabs/query-sessions.service';
import { OpenTabsService } from './open-tabs.service';

const local: ConnectionConfig = {
  id: 'c1',
  name: 'Local',
  engine: 'postgres',
  host: 'localhost',
  port: 54329,
  user: 'oxbow',
  database: null,
  tls: 'prefer',
  caFile: null,
  clientCertificate: null,
  secretRef: null,
  ssh: null,
  queryTimeoutSeconds: null,
  readOnly: false,
};

const saved = (id: string, name: string, sql: string): SavedQuery => ({
  id,
  connectionId: 'c1',
  name,
  sql,
  updatedAtMs: 1,
  folderId: null,
});

describe('OpenTabsService', () => {
  let layout: OpenTabs;
  let queries: SavedQuery[];
  let writes: OpenTabs[];
  let failLoading: boolean;
  let openSession: () => unknown;
  let sessionState: SessionStateService;
  let tabs: TabsService;

  beforeEach(() => {
    layout = { tabs: [], active: null };
    queries = [saved('q1', 'Late shipments', 'select 1'), saved('q2', 'Refunds', 'select 2')];
    writes = [];
    failLoading = false;
    openSession = () => 'session-1';
    mockIPC((cmd, args?: InvokeArgs) => {
      switch (cmd) {
        case 'open_session':
          return openSession();
        case 'session_time_zone':
          return 'UTC';
        case 'load_open_tabs':
          return failLoading ? Promise.reject({ kind: 'savedQueriesCorrupt' }) : layout;
        case 'list_saved_queries':
          return queries;
        case 'save_open_tabs':
          writes.push((args as { tabs: OpenTabs }).tabs);
          return null;
        default:
          return null;
      }
    });
    TestBed.inject(OpenTabsService);
    sessionState = TestBed.inject(SessionStateService);
    tabs = TestBed.inject(TabsService);
  });

  afterEach(() => clearMocks());

  const titles = () => tabs.tabs().map((tab) => tab.title);

  it('reopens the tabs while the workspace shows a connection that is opening, and only once', async () => {
    layout = {
      tabs: [
        { kind: 'query', queryId: 'q2' },
        { kind: 'table', schema: 'public', table: 'orders', tableKind: 'table' },
      ],
      active: 0,
    };
    let finishOpening!: () => void;
    openSession = () => new Promise((done) => (finishOpening = () => done('session-1')));

    const connecting = sessionState.connect(local, { showWorkspace: true });
    await vi.waitFor(() => expect(titles()).toEqual(['Refunds', 'orders']));
    expect(sessionState.connected()).toBe(false);
    expect(tabs.active()?.title).toBe('Refunds');

    finishOpening();
    await connecting;
    expect(sessionState.connected()).toBe(true);
    expect(titles()).toEqual(['Refunds', 'orders']);
  });

  it('closes the reopened tabs when the connection fails to open', async () => {
    layout = { tabs: [{ kind: 'query', queryId: 'q1' }], active: 0 };
    openSession = () => Promise.reject({ kind: 'authenticationFailed', message: 'denied' });

    await expect(sessionState.connect(local, { showWorkspace: true })).rejects.toBeTruthy();

    expect(titles()).toEqual([]);
    expect(sessionState.inWorkspace()).toBe(false);
  });

  it('reopens the tabs of last time in order and selects the one that was active', async () => {
    layout = {
      tabs: [
        { kind: 'table', schema: 'public', table: 'orders', tableKind: 'table' },
        { kind: 'query', queryId: 'q2' },
        { kind: 'query', queryId: 'q1' },
        { kind: 'table', schema: null, table: 'users', tableKind: 'view' },
      ],
      active: 2,
    };

    await sessionState.connect(local);

    expect(titles()).toEqual(['orders', 'Refunds', 'Late shipments', 'users']);
    expect(tabs.active()?.title).toBe('Late shipments');
    expect(tabs.tabs().map((tab) => tab.kind === 'table' && tab.tableKind)).toEqual([
      'table',
      false,
      false,
      'view',
    ]);
  });

  it('puts the saved SQL back in the restored query tabs', async () => {
    layout = { tabs: [{ kind: 'query', queryId: 'q2' }], active: 0 };

    await sessionState.connect(local);

    expect(TestBed.inject(QuerySessionsService).get(tabs.activeId()!)?.script()).toBe('select 2');
  });

  it('selects the last tab of the layout when the layout has no active one', async () => {
    layout = {
      tabs: [
        { kind: 'query', queryId: 'q1' },
        { kind: 'query', queryId: 'q2' },
      ],
      active: null,
    };

    await sessionState.connect(local);

    expect(titles()).toEqual(['Late shipments', 'Refunds']);
    expect(tabs.active()?.title).toBe('Refunds');
  });

  it('opens nothing when there is nothing to restore', async () => {
    await sessionState.connect(local);

    expect(tabs.tabs()).toEqual([]);
    expect(tabs.active()).toBeNull();
  });

  it('skips a query that was deleted since and still finds the active tab', async () => {
    layout = {
      tabs: [
        { kind: 'query', queryId: 'gone' },
        { kind: 'query', queryId: 'q1' },
      ],
      active: 1,
    };

    await sessionState.connect(local);

    expect(titles()).toEqual(['Late shipments']);
    expect(tabs.active()?.title).toBe('Late shipments');
  });

  it('does not overwrite the saved layout while the tabs are being restored', async () => {
    layout = { tabs: [{ kind: 'query', queryId: 'q1' }], active: 0 };

    await sessionState.connect(local);
    TestBed.tick();
    await Promise.resolve();

    expect(writes).toEqual([]);
  });

  it('writes the layout when a tab opens, closes or is selected', async () => {
    layout = { tabs: [{ kind: 'query', queryId: 'q1' }], active: 0 };
    await sessionState.connect(local);

    tabs.openTable({ schema: 'public', table: 'orders' }, 'view');
    TestBed.tick();
    await vi.waitFor(() => expect(writes).toHaveLength(1));
    expect(writes[0]).toEqual({
      tabs: [
        { kind: 'query', queryId: 'q1' },
        { kind: 'table', schema: 'public', table: 'orders', tableKind: 'view' },
      ],
      active: 1,
    });

    tabs.select('query:q1');
    TestBed.tick();
    await vi.waitFor(() => expect(writes).toHaveLength(2));
    expect(writes[1].active).toBe(0);

    tabs.closeActive();
    TestBed.tick();
    await vi.waitFor(() => expect(writes).toHaveLength(3));
    expect(writes[2]).toEqual({
      tabs: [{ kind: 'table', schema: 'public', table: 'orders', tableKind: 'view' }],
      active: 0,
    });
  });

  it('leaves the Agent Activity tab out of the layout it writes', async () => {
    layout = { tabs: [{ kind: 'query', queryId: 'q1' }], active: 0 };
    await sessionState.connect(local);

    tabs.openAgent();
    tabs.openTable({ schema: 'public', table: 'orders' }, 'table');
    TestBed.tick();
    await vi.waitFor(() => expect(writes.length).toBeGreaterThan(0));
    expect(writes.at(-1)).toEqual({
      tabs: [
        { kind: 'query', queryId: 'q1' },
        { kind: 'table', schema: 'public', table: 'orders', tableKind: 'table' },
      ],
      active: 1,
    });
  });

  it('does not forget the layout when the connection is left', async () => {
    layout = { tabs: [{ kind: 'query', queryId: 'q1' }], active: 0 };
    await sessionState.connect(local);

    await sessionState.disconnect();
    TestBed.tick();
    await Promise.resolve();

    expect(writes).toEqual([]);
  });

  it('writes nothing in a session whose layout could not be read', async () => {
    failLoading = true;

    await sessionState.connect(local);
    tabs.openTable({ schema: null, table: 'orders' });
    TestBed.tick();
    await Promise.resolve();

    expect(writes).toEqual([]);
    expect(sessionState.connected()).toBe(true);
  });
});
