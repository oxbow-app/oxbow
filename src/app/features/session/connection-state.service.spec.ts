import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { ConnectionIpcService } from '@connections/ipc/connection-ipc.service';
import { notifyConnectionReset } from '@core/ipc/connection-reset-observer';
import { ConnectionEvent } from '@connections/ipc/connection-event';
import { ConnectionStatus } from '@connections/ipc/connection-status';
import { ConnectionStateService, RECONNECTED_NOTE_MS } from './connection-state.service';
import { SessionStateService } from './session-state.service';

describe('ConnectionStateService', () => {
  const resetError = {
    kind: 'connectionReset',
    statementMayHaveRun: true,
    transactionLost: true,
    reconnected: true,
    message: 'lost',
  } as const;
  const sessionId = signal<string | null>('s1');
  let emit: (event: ConnectionEvent) => void;
  let statusResult: ConnectionStatus;
  let reconnectResult: Promise<ConnectionStatus>;

  function create(): ConnectionStateService {
    TestBed.configureTestingModule({
      providers: [
        { provide: SessionStateService, useValue: { sessionId } },
        {
          provide: ConnectionIpcService,
          useValue: {
            onEvent: (handler: (event: ConnectionEvent) => void) => {
              emit = handler;
              return Promise.resolve(() => undefined);
            },
            status: () => Promise.resolve(statusResult),
            reconnect: () => reconnectResult,
          },
        },
      ],
    });
    const service = TestBed.inject(ConnectionStateService);
    TestBed.tick();
    return service;
  }

  async function settle(): Promise<void> {
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
  }

  beforeEach(() => {
    vi.useFakeTimers();
    sessionId.set('s1');
    statusResult = 'connected';
    reconnectResult = Promise.resolve('connected');
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('reads the status of the session when it opens', async () => {
    statusResult = 'lost';
    const service = create();
    await settle();

    expect(service.status()).toBe('lost');
  });

  it('follows the events of the active session', async () => {
    const service = create();
    await settle();

    emit({ kind: 'reconnecting', sessionId: 's1' });
    expect(service.status()).toBe('reconnecting');

    emit({ kind: 'reconnectFailed', sessionId: 's1', message: 'refused' });
    expect(service.status()).toBe('lost');
    expect(service.failureMessage()).toBe('refused');
  });

  it('ignores the events of another session', async () => {
    const service = create();
    await settle();

    emit({ kind: 'reconnecting', sessionId: 'other' });

    expect(service.status()).toBe('connected');
  });

  it('shows the reconnected note for a few seconds', async () => {
    const service = create();
    await settle();

    emit({ kind: 'reconnected', sessionId: 's1', transactionLost: false });
    expect(service.reconnectedNote()).toBe(true);
    expect(service.transactionLost()).toBe(false);

    vi.advanceTimersByTime(RECONNECTED_NOTE_MS);
    expect(service.reconnectedNote()).toBe(false);
  });

  it('keeps the lost-transaction warning until dismissed', async () => {
    const service = create();
    await settle();

    emit({ kind: 'reconnected', sessionId: 's1', transactionLost: true });
    vi.advanceTimersByTime(RECONNECTED_NOTE_MS);
    expect(service.transactionLost()).toBe(true);

    service.dismissTransactionLost();
    expect(service.transactionLost()).toBe(false);
  });

  it('flags a lost transaction reported by a connectionReset error', async () => {
    const service = create();
    await settle();

    notifyConnectionReset(resetError, 's1');

    expect(service.transactionLost()).toBe(true);
  });

  it('ignores a connectionReset error from another session', async () => {
    const service = create();
    await settle();

    notifyConnectionReset(resetError, 'other');
    notifyConnectionReset(resetError, null);

    expect(service.transactionLost()).toBe(false);
  });

  it('reconnects on request and takes the resulting status', async () => {
    statusResult = 'lost';
    const service = create();
    await settle();

    const done = service.reconnect();
    expect(service.status()).toBe('reconnecting');
    await done;

    expect(service.status()).toBe('connected');
  });

  it('stays lost when the reconnect fails', async () => {
    statusResult = 'lost';
    reconnectResult = Promise.reject({ kind: 'unreachable', message: 'refused' });
    const service = create();
    await settle();

    await service.reconnect();

    expect(service.status()).toBe('lost');
  });

  it('starts over when the session changes', async () => {
    const service = create();
    await settle();
    emit({ kind: 'reconnected', sessionId: 's1', transactionLost: true });

    sessionId.set('s2');
    TestBed.tick();
    await settle();

    expect(service.transactionLost()).toBe(false);
    expect(service.status()).toBe('connected');
  });
});
