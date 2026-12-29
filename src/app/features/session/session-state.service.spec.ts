import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from './session-state.service';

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

describe('SessionStateService', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let state: SessionStateService;
  let savedConnections: ConnectionConfig[] = [];

  beforeEach(() => {
    calls = [];
    savedConnections = [];
    let sessions = 0;
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'open_session') {
        sessions += 1;
        return `session-${sessions}`;
      }
      if (cmd === 'list_connections') {
        return savedConnections;
      }
      return cmd === 'session_time_zone' ? 'America/Santiago' : null;
    });
    state = TestBed.inject(SessionStateService);
  });

  afterEach(() => clearMocks());

  it('opens a session and reads its time zone', async () => {
    await state.connect(local);

    expect(state.connection()).toEqual(local);
    expect(state.sessionId()).toBe('session-1');
    expect(state.timeZone()).toBe('America/Santiago');
    expect(state.connected()).toBe(true);
    expect(calls.map((call) => call.cmd)).toEqual([
      'open_session',
      'list_connections',
      'session_time_zone',
    ]);
    expect(calls[0].args).toEqual({ connectionId: 'c1' });
  });

  it('takes the engine the backend detected, so a MySQL connection that is MariaDB shows as such', async () => {
    const saved: ConnectionConfig = { ...local, engine: 'mySql' };
    savedConnections = [{ ...saved, engine: 'mariaDb' }];

    await state.connect(saved);

    expect(state.connection()?.engine).toBe('mariaDb');
  });

  it('opens no tab by itself: the empty state shows until something is restored or created', async () => {
    await state.connect(local);

    expect(TestBed.inject(TabsService).tabs()).toEqual([]);
  });

  it('runs the connected hooks once the session is the active one', async () => {
    let seen: { connectionId: string | undefined; sessionId: string | null } | undefined;
    state.onConnected(async (connection) => {
      seen = { connectionId: connection.id, sessionId: state.sessionId() };
    });

    await state.connect(local);

    expect(seen).toEqual({ connectionId: 'c1', sessionId: 'session-1' });
  });

  it('runs the leaving hooks while the tabs still exist, and ignores a hook that fails', async () => {
    const tabs = TestBed.inject(TabsService);
    let tabsDuringHook = -1;
    state.onLeaving(() => Promise.reject(new Error('disk full')));
    state.onLeaving(async () => {
      tabsDuringHook = tabs.tabs().length;
    });
    await state.connect(local);
    tabs.openTable({ schema: null, table: 'orders' });

    await state.disconnect();

    expect(tabsDuringHook).toBe(1);
    expect(state.connected()).toBe(false);
  });

  it('does not run the leaving hooks when nothing is connected', async () => {
    let runs = 0;
    state.onLeaving(async () => {
      runs += 1;
    });

    await state.disconnect();
    await state.connect(local);

    expect(runs).toBe(0);
  });

  it('marks the connection as connecting while the session opens', async () => {
    const connecting = state.connect(local);

    expect(state.connectingId()).toBe('c1');
    expect(state.switchingTo()).toBe('Local');
    await connecting;
    expect(state.connectingId()).toBeNull();
    expect(state.switchingTo()).toBeNull();
  });

  it('stays disconnected and rejects with the typed error when the session cannot open', async () => {
    mockIPC(() => Promise.reject({ kind: 'unreachable', message: 'connection refused' }));

    await expect(state.connect(local)).rejects.toEqual({
      kind: 'unreachable',
      message: 'connection refused',
    });
    expect(state.connected()).toBe(false);
    expect(state.connectingId()).toBeNull();
  });

  it('connects without a time zone when it cannot be read', async () => {
    mockIPC((cmd) => {
      if (cmd === 'session_time_zone') {
        return Promise.reject({ kind: 'sessionNotFound', sessionId: 'session-1' });
      }
      return 'session-1';
    });

    await state.connect(local);

    expect(state.sessionId()).toBe('session-1');
    expect(state.timeZone()).toBeNull();
  });

  it('closes the previous session when connecting again', async () => {
    await state.connect(local);
    await state.connect({ ...local, id: 'c2', name: 'Other' });

    expect(calls.map((call) => call.cmd)).toContain('close_session');
    expect(calls.find((call) => call.cmd === 'close_session')?.args).toEqual({
      sessionId: 'session-1',
    });
    expect(state.sessionId()).toBe('session-2');
  });

  it('moves to another connection without waiting for the old session to close', async () => {
    await state.connect(local);
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'close_session') return new Promise(() => undefined);
      return cmd === 'open_session' ? 'session-2' : null;
    });

    await state.connect({ ...local, id: 'c2', name: 'Other' });

    expect(state.connected()).toBe(true);
    expect(state.sessionId()).toBe('session-2');
    expect(calls.find((call) => call.cmd === 'close_session')?.args).toEqual({
      sessionId: 'session-1',
    });
  });

  it('disconnects, closing the session and the tabs', async () => {
    await state.connect(local);

    await state.disconnect();

    expect(state.connected()).toBe(false);
    expect(state.timeZone()).toBeNull();
    expect(TestBed.inject(TabsService).tabs()).toEqual([]);
    expect(calls.at(-1)).toEqual({ cmd: 'close_session', args: { sessionId: 'session-1' } });
  });

  it('disconnects even when the backend already dropped the session', async () => {
    await state.connect(local);
    mockIPC(() => Promise.reject({ kind: 'sessionNotFound', sessionId: 'session-1' }));

    await expect(state.disconnect()).resolves.toBeUndefined();
    expect(state.connected()).toBe(false);
  });

  it('takes the time zone a statement reports', async () => {
    await state.connect(local);

    state.updateTimeZone('UTC');

    expect(state.timeZone()).toBe('UTC');
  });
});

describe('SessionStateService.switchDatabase', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let state: SessionStateService;
  let failSwitch: boolean;

  beforeEach(async () => {
    calls = [];
    failSwitch = false;
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'open_session') {
        return 'session-1';
      }
      if (cmd === 'switch_database') {
        if (failSwitch) {
          throw { kind: 'query', message: 'no such database' };
        }
        return 'session-2';
      }
      return cmd === 'session_time_zone' ? '+00:00' : null;
    });
    state = TestBed.inject(SessionStateService);
    await state.connect(local);
  });

  afterEach(() => clearMocks());

  it('moves to the new session, closes the tabs and runs the hooks with reason switch', async () => {
    const tabs = TestBed.inject(TabsService);
    tabs.openTable({ schema: null, table: 'orders' });
    const reasons: string[] = [];
    state.onConnected(async (_connection, reason) => {
      reasons.push(reason);
    });
    let left = 0;
    let switchingTo: string | null = null;
    state.onLeaving(async () => {
      left += 1;
      switchingTo = state.switchingTo();
    });

    await state.switchDatabase('other');

    expect(switchingTo).toBe('other');
    expect(state.switchingTo()).toBeNull();
    expect(state.sessionId()).toBe('session-2');
    expect(state.connection()).toEqual(local);
    expect(tabs.tabs()).toEqual([]);
    expect(reasons).toEqual(['switch']);
    expect(left).toBe(1);
    expect(calls.find((call) => call.cmd === 'switch_database')?.args).toEqual({
      sessionId: 'session-1',
      database: 'other',
    });
  });

  it('keeps the workspace as it was when the switch fails', async () => {
    const tabs = TestBed.inject(TabsService);
    tabs.openTable({ schema: null, table: 'orders' });
    failSwitch = true;

    await expect(state.switchDatabase('missing')).rejects.toBeDefined();

    expect(state.sessionId()).toBe('session-1');
    expect(tabs.tabs()).toHaveLength(1);
    expect(state.connectingId()).toBeNull();
  });

  it('keeps the tab the user agreed to discard when the switch then fails', async () => {
    const tabs = TestBed.inject(TabsService);
    const tab = tabs.openTable({ schema: null, table: 'orders' });
    tabs.addCloseGuard((id) => id === tab.id);
    failSwitch = true;

    const switching = state.switchDatabase('missing');
    await vi.waitFor(() => expect(tabs.closeHeld()).toEqual([tab]));
    tabs.confirmClose();

    await expect(switching).rejects.toBeDefined();
    expect(state.sessionId()).toBe('session-1');
    expect(tabs.tabs()).toEqual([tab]);
  });

  it('keeps the database when the user keeps their unsaved grid edits', async () => {
    const tabs = TestBed.inject(TabsService);
    const tab = tabs.openTable({ schema: null, table: 'orders' });
    tabs.addCloseGuard((id) => id === tab.id);

    const switching = state.switchDatabase('other');
    await vi.waitFor(() => expect(tabs.closeHeld()).toEqual([tab]));
    tabs.cancelClose();

    await expect(switching).resolves.toBe(false);
    expect(state.sessionId()).toBe('session-1');
    expect(calls.some((call) => call.cmd === 'switch_database')).toBe(false);
  });
});

describe('SessionStateService: leave', () => {
  afterEach(() => clearMocks());

  it('stays connected when a check before leaving says no, and leaves when it says yes', async () => {
    mockIPC((cmd) => (cmd === 'open_session' ? 'session-1' : null));
    const state = TestBed.inject(SessionStateService);
    await state.connect(local);
    let answer = false;
    state.onBeforeLeave(() => Promise.resolve(answer));

    await expect(state.leave()).resolves.toBe(false);
    expect(state.connected()).toBe(true);

    answer = true;
    await expect(state.leave()).resolves.toBe(true);
    expect(state.connected()).toBe(false);
  });

  it('disconnects only after the user discards the unsaved grid edits', async () => {
    mockIPC((cmd) =>
      cmd === 'open_session' ? 'session-1' : cmd === 'session_time_zone' ? '+00:00' : null,
    );
    const state = TestBed.inject(SessionStateService);
    const tabs = TestBed.inject(TabsService);
    await state.connect(local);
    const tab = tabs.openTable({ schema: null, table: 'orders' });
    tabs.addCloseGuard((id) => id === tab.id);

    const kept = state.leave();
    await vi.waitFor(() => expect(tabs.closeHeld()).toEqual([tab]));
    tabs.cancelClose();
    await expect(kept).resolves.toBe(false);
    expect(state.connected()).toBe(true);

    const left = state.leave();
    await vi.waitFor(() => expect(tabs.closeHeld()).toEqual([tab]));
    tabs.confirmClose();
    await expect(left).resolves.toBe(true);
    expect(state.connected()).toBe(false);
  });
});

describe('SessionStateService.switchConnection', () => {
  const other: ConnectionConfig = { ...local, id: 'c2', name: 'Other' };
  let state: SessionStateService;
  let failOpen: boolean;
  let opened: string[];

  beforeEach(async () => {
    failOpen = false;
    opened = [];
    mockIPC((cmd, args) => {
      if (cmd === 'open_session') {
        if (failOpen) {
          throw { kind: 'connection', message: 'refused' };
        }
        opened.push((args as { connectionId: string }).connectionId);
        return `session-${opened.length}`;
      }
      return cmd === 'session_time_zone' ? 'UTC' : null;
    });
    state = TestBed.inject(SessionStateService);
    await state.connect(local);
  });

  afterEach(() => clearMocks());

  it('connects to the other connection and runs the leaving hooks of the old one', async () => {
    let left = 0;
    state.onLeaving(async () => void (left += 1));

    await expect(state.switchConnection(other)).resolves.toBe(true);

    expect(state.connection()?.id).toBe('c2');
    expect(left).toBe(1);
  });

  it('does nothing for the current connection', async () => {
    await expect(state.switchConnection(local)).resolves.toBe(false);

    expect(opened).toEqual(['c1']);
  });

  it('asks about unsaved tab edits first and stays put when the user keeps them', async () => {
    const tabs = TestBed.inject(TabsService);
    tabs.openTable({ schema: 'public', table: 'orders' });
    tabs.addCloseGuard(() => true);

    const switching = state.switchConnection(other);
    expect(tabs.closeHeld()).toHaveLength(1);
    tabs.cancelClose();

    await expect(switching).resolves.toBe(false);
    expect(state.connection()?.id).toBe('c1');
    expect(opened).toEqual(['c1']);
  });

  it('rejects and keeps the current workspace when the new connection fails', async () => {
    failOpen = true;

    await expect(state.switchConnection(other)).rejects.toBeDefined();

    expect(state.connection()?.id).toBe('c1');
    expect(state.connectingId()).toBeNull();
  });

  it('keeps the tab the user agreed to discard when the new connection then fails', async () => {
    const tabs = TestBed.inject(TabsService);
    const tab = tabs.openTable({ schema: 'public', table: 'orders' });
    tabs.addCloseGuard(() => true);
    failOpen = true;

    const switching = state.switchConnection(other);
    tabs.confirmClose();

    await expect(switching).rejects.toBeDefined();
    expect(state.connection()?.id).toBe('c1');
    expect(tabs.tabs()).toEqual([tab]);
  });

  it('closes the tabs once the new connection is open', async () => {
    const tabs = TestBed.inject(TabsService);
    tabs.openTable({ schema: 'public', table: 'orders' });
    tabs.addCloseGuard(() => true);

    const switching = state.switchConnection(other);
    tabs.confirmClose();

    await expect(switching).resolves.toBe(true);
    expect(tabs.tabs()).toEqual([]);
  });
});
