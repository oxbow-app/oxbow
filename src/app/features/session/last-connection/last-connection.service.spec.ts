import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { LastConnectionService } from '@session/last-connection/last-connection.service';
import { SessionStateService } from '@session/session-state.service';

const staging: ConnectionConfig = {
  id: 'c2',
  name: 'Staging',
  engine: 'postgres',
  host: 'localhost',
  port: 54329,
  user: 'oxbow',
  database: 'oxbow',
  tls: 'prefer',
  caFile: null,
  clientCertificate: null,
  secretRef: null,
  ssh: null,
  queryTimeoutSeconds: null,
  readOnly: false,
};

describe('LastConnectionService', () => {
  let openSession: () => unknown;

  beforeEach(() => {
    localStorage.setItem('oxbow.lastConnection', 'c2');
    openSession = () => 'session-1';
    mockIPC((cmd) => {
      switch (cmd) {
        case 'list_connections':
          return [staging];
        case 'open_session':
          return openSession();
        case 'session_time_zone':
          return 'UTC';
        default:
          return null;
      }
    });
  });

  afterEach(() => {
    clearMocks();
    localStorage.removeItem('oxbow.lastConnection');
    localStorage.removeItem('oxbow.reopenLastConnection');
  });

  it('shows the connection of last time while it opens, then connects and ends the reopen', async () => {
    let finishOpening!: () => void;
    openSession = () => new Promise((done) => (finishOpening = () => done('session-1')));
    const last = TestBed.inject(LastConnectionService);
    const sessionState = TestBed.inject(SessionStateService);
    expect(last.reopening()).toBe(true);

    const reopened = last.reopen();
    await vi.waitFor(() => expect(sessionState.inWorkspace()).toBe(true));
    expect(sessionState.connection()?.id).toBe('c2');
    expect(sessionState.connected()).toBe(false);
    expect(sessionState.sessionId()).toBeNull();

    finishOpening();
    await reopened;
    expect(sessionState.sessionId()).toBe('session-1');
    expect(last.reopening()).toBe(false);
    expect(last.takeStartupFailure()).toBeNull();
  });

  it('closes the workspace and hands a failure to the connection list', async () => {
    openSession = () => Promise.reject({ kind: 'authenticationFailed', message: 'denied' });
    const last = TestBed.inject(LastConnectionService);
    const sessionState = TestBed.inject(SessionStateService);

    await last.reopen();

    expect(sessionState.inWorkspace()).toBe(false);
    expect(last.reopening()).toBe(false);
    expect(last.takeStartupFailure()?.connection.id).toBe('c2');
  });

  it('abandons the connection when the user disconnects while it opens', async () => {
    let finishOpening!: () => void;
    openSession = () => new Promise((done) => (finishOpening = () => done('session-1')));
    const last = TestBed.inject(LastConnectionService);
    const sessionState = TestBed.inject(SessionStateService);
    const reopened = last.reopen();
    await vi.waitFor(() => expect(sessionState.inWorkspace()).toBe(true));

    await last.disconnect();
    finishOpening();
    await reopened;

    expect(sessionState.inWorkspace()).toBe(false);
    expect(sessionState.connected()).toBe(false);
    expect(localStorage.getItem('oxbow.lastConnection')).toBeNull();
  });

  it('does not reopen when Settings turns that off', () => {
    localStorage.setItem('oxbow.reopenLastConnection', 'false');

    expect(TestBed.inject(LastConnectionService).reopening()).toBe(false);
  });
});
