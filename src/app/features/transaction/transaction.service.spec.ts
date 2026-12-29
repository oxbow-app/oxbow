import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { SessionStateService } from '@session/session-state.service';
import { LeaveCheck } from '@session/models/workspace-hooks';
import { TransactionIpcService } from './ipc/transaction-ipc.service';
import { TransactionEvent, TransactionState } from './ipc/transaction-state';
import { TransactionService } from './transaction.service';

describe('TransactionService', () => {
  const closed: TransactionState = {
    manualCommit: true,
    open: false,
    failed: false,
    statements: 0,
    schemaChangesCommit: false,
  };
  const open: TransactionState = { ...closed, open: true, statements: 2 };
  const sessionId = signal<string | null>('s1');
  let emit: (event: TransactionEvent) => void;
  let leaveCheck: LeaveCheck;
  let initial: TransactionState;
  let commitResult: Promise<TransactionState>;
  let ipc: {
    setManualCommit: ReturnType<typeof vi.fn>;
    setBeginOnReads: ReturnType<typeof vi.fn>;
    commit: ReturnType<typeof vi.fn>;
    rollback: ReturnType<typeof vi.fn>;
  };

  async function create(): Promise<TransactionService> {
    ipc = {
      setBeginOnReads: vi.fn(() => Promise.resolve()),
      setManualCommit: vi.fn((_: string, manual: boolean) =>
        Promise.resolve({ ...closed, manualCommit: manual }),
      ),
      commit: vi.fn(() => commitResult),
      rollback: vi.fn(() => Promise.resolve(closed)),
    };
    TestBed.configureTestingModule({
      providers: [
        {
          provide: SessionStateService,
          useValue: {
            sessionId,
            connected: () => sessionId() !== null,
            readOnly: () => false,
            onBeforeLeave: (check: LeaveCheck) => (leaveCheck = check),
          },
        },
        {
          provide: TransactionIpcService,
          useValue: {
            ...ipc,
            onEvent: (handler: (event: TransactionEvent) => void) => {
              emit = handler;
              return Promise.resolve(() => undefined);
            },
            state: () => Promise.resolve(initial),
          },
        },
      ],
    });
    const service = TestBed.inject(TransactionService);
    TestBed.tick();
    await settle();
    return service;
  }

  async function settle(): Promise<void> {
    for (let turn = 0; turn < 4; turn++) {
      await Promise.resolve();
    }
  }

  beforeEach(() => {
    sessionId.set('s1');
    initial = closed;
    commitResult = Promise.resolve(closed);
  });

  it('reads the state of the session when it opens and follows its events', async () => {
    initial = open;
    const service = await create();
    expect(service.state()).toEqual(open);

    emit({ sessionId: 'other', ...closed });
    expect(service.state()).toEqual(open);

    emit({ sessionId: 's1', ...closed, statements: 0 });
    expect(service.state().open).toBe(false);
  });

  it('toggles manual commit on the active session', async () => {
    initial = { ...closed, manualCommit: false };
    const service = await create();

    await service.toggleManualCommit();

    expect(ipc.setManualCommit).toHaveBeenCalledWith('s1', true);
    expect(service.state().manualCommit).toBe(true);
  });

  it('lets the window leave at once with no transaction open', async () => {
    await create();

    await expect(leaveCheck()).resolves.toBe(true);
  });

  it('asks before leaving an open transaction and leaves once it is committed', async () => {
    initial = open;
    const service = await create();

    const leaving = leaveCheck();
    expect(service.leaving()).toBe(true);
    await service.answerLeave('commit');

    await expect(leaving).resolves.toBe(true);
    expect(ipc.commit).toHaveBeenCalledWith('s1');
    expect(service.leaving()).toBe(false);
  });

  it('stays when the user cancels leaving', async () => {
    initial = open;
    const service = await create();

    const leaving = leaveCheck();
    await service.answerLeave('stay');

    await expect(leaving).resolves.toBe(false);
    expect(ipc.rollback).not.toHaveBeenCalled();
  });

  it('keeps asking with the error when the commit fails', async () => {
    initial = open;
    commitResult = Promise.reject({ kind: 'transactionRefused', reason: 'transactionFailed' });
    const service = await create();

    void leaveCheck();
    await service.answerLeave('commit');

    expect(service.leaving()).toBe(true);
    expect(service.error()?.title).toContain('can only be rolled back');
  });
});
