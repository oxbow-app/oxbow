import { Service, computed, effect, inject, signal, untracked } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { SessionStateService } from '@session/session-state.service';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { ErrorDescription } from '@shared/errors/error-description';
import { TransactionIpcService } from './ipc/transaction-ipc.service';
import { isTransactionState } from './ipc/is-transaction-state';
import { TransactionEvent, TransactionState } from './ipc/transaction-state';
import { unlistenOnDestroy } from '@core/ipc/unlisten-on-destroy';
import { WorkspacePreferencesService } from '@shared/preferences/workspace-preferences.service';

/** Auto-commit and no transaction: what a session starts with. */
const AUTO_COMMIT: TransactionState = {
  manualCommit: false,
  open: false,
  failed: false,
  statements: 0,
  schemaChangesCommit: false,
};

/** How the user ends the transaction before leaving the connection, or stays. */
export type LeaveChoice = 'commit' | 'rollback' | 'stay';

/**
 * Manual commit mode and the transaction open on the window's session, fed by the backend's `session-transaction`
 * events and by a state query whenever the session changes. The mode is the window's: every tab shares the session's
 * connection, so a transaction opened from one tab holds the statements of all of them. Disconnecting, switching
 * connection or database, and quitting ask first while a transaction is open.
 */
@Service()
export class TransactionService {
  private readonly ipc = inject(TransactionIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly preferences = inject(WorkspacePreferencesService);

  private readonly current = signal<TransactionState>(AUTO_COMMIT);
  private readonly working = signal(false);
  private readonly failure = signal<ErrorDescription | null>(null);
  private readonly askingToLeave = signal(false);
  /** Answers `confirmLeave` once the user chose. */
  private answer: ((leave: boolean) => void) | null = null;

  readonly state = this.current.asReadonly();
  /** A commit, rollback or mode change is on its way. */
  readonly busy = this.working.asReadonly();
  /** Why the last commit, rollback or mode change failed; cleared by the next one. */
  readonly error = this.failure.asReadonly();
  /** Leaving waits for the user to end the open transaction. */
  readonly leaving = this.askingToLeave.asReadonly();
  /** Manual commit can be turned on: a connection is open and it may change data. */
  readonly available = computed(
    () => this.sessionState.connected() && !this.sessionState.readOnly(),
  );

  constructor() {
    unlistenOnDestroy(this.ipc.onEvent((event) => this.handle(event)));
    this.sessionState.onBeforeLeave(() => this.confirmLeave());

    // Settings > General: whether plain reads open the transaction too. Sent for every new session and change.
    effect(() => {
      const sessionId = this.sessionState.sessionId();
      const beginOnReads = this.preferences.beginOnReads();
      if (sessionId !== null) {
        untracked(() => void this.ipc.setBeginOnReads(sessionId, beginOnReads).catch(() => undefined));
      }
    });
    effect(() => {
      const sessionId = this.sessionState.sessionId();
      untracked(() => void this.refresh(sessionId));
    });
  }

  /** The Manual Commit toggle. Turning it off leaves an open transaction open, with its Commit and Roll Back. */
  async toggleManualCommit(): Promise<void> {
    const manual = !this.current().manualCommit;
    await this.act((sessionId) => this.ipc.setManualCommit(sessionId, manual));
  }

  /** Resolves whether it committed. */
  commit(): Promise<boolean> {
    return this.act((sessionId) => this.ipc.commit(sessionId));
  }

  /** Resolves whether it rolled back. */
  rollback(): Promise<boolean> {
    return this.act((sessionId) => this.ipc.rollback(sessionId));
  }

  /**
   * Before the window leaves the session: resolves true at once with no transaction open; otherwise asks
   * (`leaving`) and resolves with the answer to `answerLeave`.
   */
  confirmLeave(): Promise<boolean> {
    if (!this.current().open) {
      return Promise.resolve(true);
    }
    this.answer?.(false);
    this.failure.set(null);
    this.askingToLeave.set(true);
    return new Promise((resolve) => (this.answer = resolve));
  }

  /** Ends the transaction as the user chose and lets the window leave, or stays. A failed end keeps asking. */
  async answerLeave(choice: LeaveChoice): Promise<void> {
    if (choice === 'stay') {
      this.settle(false);
      return;
    }
    const ended = choice === 'commit' ? await this.commit() : await this.rollback();
    if (ended) {
      this.settle(true);
    }
  }

  private settle(leave: boolean): void {
    this.askingToLeave.set(false);
    const answer = this.answer;
    this.answer = null;
    answer?.(leave);
  }

  /** Runs one change on the active session and takes the state it resolves with. Resolves whether it worked. */
  private async act(change: (sessionId: string) => Promise<TransactionState>): Promise<boolean> {
    const sessionId = this.sessionState.sessionId();
    if (sessionId === null || this.working()) {
      return false;
    }
    this.working.set(true);
    this.failure.set(null);
    try {
      this.take(sessionId, await change(sessionId));
      return true;
    } catch (rejection) {
      this.failure.set(describeIpcError(toIpcError(rejection)));
      return false;
    } finally {
      this.working.set(false);
    }
  }

  private async refresh(sessionId: string | null): Promise<void> {
    this.current.set(AUTO_COMMIT);
    this.failure.set(null);
    if (sessionId === null) {
      return;
    }
    try {
      this.take(sessionId, await this.ipc.state(sessionId));
    } catch {
      // The session may be gone; the next command reports it.
    }
  }

  /** Keeps a state a command answered with, unless the window moved to another session meanwhile. */
  private take(sessionId: string, state: TransactionState): void {
    if (this.sessionState.sessionId() === sessionId && isTransactionState(state)) {
      this.current.set(state);
    }
  }

  private handle({ sessionId, ...state }: TransactionEvent): void {
    if (sessionId !== this.sessionState.sessionId()) {
      return;
    }
    this.current.set(state);
  }
}
