import { DestroyRef, Service, effect, inject, signal, untracked } from '@angular/core';
import { ConnectionIpcService } from '@connections/ipc/connection-ipc.service';
import { observeConnectionResets } from '@core/ipc/connection-reset-observer';
import { ConnectionEvent } from '@connections/ipc/connection-event';
import { ConnectionStatus } from '@connections/ipc/connection-status';
import { SessionStateService } from './session-state.service';
import { unlistenOnDestroy } from '@core/ipc/unlisten-on-destroy';

/** How long the "Reconnected" note stays before it fades. */
export const RECONNECTED_NOTE_MS = 4000;

/**
 * Whether the active session's connection is up, being replaced or lost, fed by the backend's
 * `session-connection` events and by a status query whenever the active session changes. Also remembers a
 * lost transaction until the user dismisses the warning.
 */
@Service()
export class ConnectionStateService {
  private readonly ipc = inject(ConnectionIpcService);
  private readonly sessionState = inject(SessionStateService);

  private readonly state = signal<ConnectionStatus>('connected');
  private readonly failure = signal<string | null>(null);
  private readonly justReconnected = signal(false);
  private readonly lostTransaction = signal(false);
  private noteTimer: ReturnType<typeof setTimeout> | undefined;

  readonly status = this.state.asReadonly();
  /** Why the last reconnect failed, when the backend said; null otherwise. */
  readonly failureMessage = this.failure.asReadonly();
  /** True for a few seconds after a reconnect. */
  readonly reconnectedNote = this.justReconnected.asReadonly();
  /** True from a reconnect that rolled back an open transaction until `dismissTransactionLost`. */
  readonly transactionLost = this.lostTransaction.asReadonly();

  constructor() {
    unlistenOnDestroy(this.ipc.onEvent((event) => this.handle(event)));
    const stopObserving = observeConnectionResets((error, sessionId) => {
      // A late error from a session the window already left must not warn about the current one.
      if (
        error.transactionLost &&
        sessionId !== null &&
        sessionId === this.sessionState.sessionId()
      ) {
        this.lostTransaction.set(true);
      }
    });
    inject(DestroyRef).onDestroy(() => {
      stopObserving();
      clearTimeout(this.noteTimer);
    });

    effect(() => {
      const sessionId = this.sessionState.sessionId();
      untracked(() => void this.refresh(sessionId));
    });
  }

  /** The Reconnect button. A failed attempt leaves the state `lost`. */
  async reconnect(): Promise<void> {
    const sessionId = this.sessionState.sessionId();
    if (sessionId === null || this.state() === 'reconnecting') {
      return;
    }
    this.state.set('reconnecting');
    try {
      const status = await this.ipc.reconnect(sessionId);
      if (this.sessionState.sessionId() === sessionId && this.state() === 'reconnecting') {
        this.state.set(status);
      }
    } catch {
      if (this.sessionState.sessionId() === sessionId) {
        this.state.set('lost');
      }
    }
  }

  dismissTransactionLost(): void {
    this.lostTransaction.set(false);
  }

  private async refresh(sessionId: string | null): Promise<void> {
    this.state.set('connected');
    this.failure.set(null);
    this.justReconnected.set(false);
    this.lostTransaction.set(false);
    if (sessionId === null) {
      return;
    }
    try {
      const status = await this.ipc.status(sessionId);
      if (this.sessionState.sessionId() === sessionId) {
        this.state.set(status);
      }
    } catch {
      // The session may be gone; the next command reports it.
    }
  }

  private handle(event: ConnectionEvent): void {
    if (event.sessionId !== this.sessionState.sessionId()) {
      return;
    }
    switch (event.kind) {
      case 'reconnecting':
        this.state.set('reconnecting');
        this.failure.set(null);
        break;
      case 'reconnected':
        this.state.set('connected');
        this.failure.set(null);
        if (event.transactionLost) {
          this.lostTransaction.set(true);
        }
        this.justReconnected.set(true);
        clearTimeout(this.noteTimer);
        this.noteTimer = setTimeout(() => this.justReconnected.set(false), RECONNECTED_NOTE_MS);
        break;
      case 'reconnectFailed':
        this.state.set('lost');
        this.failure.set(event.message);
        break;
    }
  }
}
