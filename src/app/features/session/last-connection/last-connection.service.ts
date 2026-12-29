import { DestroyRef, Service, inject, signal } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { StartupFailure } from '@connections/models/startup-failure';
import { SESSION_HOOKS_READY } from '@session/session-hooks-ready.token';
import { ConnectionsIpcService } from '@connections/ipc/connections-ipc.service';
import { SessionStateService } from '@session/session-state.service';
import { StoredPreference } from '@shared/preferences/stored-preference';
import { WorkspacePreferencesService } from '@shared/preferences/workspace-preferences.service';

/**
 * The connection the window had open, so Oxbow can open it again when it starts (Settings > General), with its tabs.
 * Quitting while connected keeps it; disconnecting by choice forgets it, so the next start shows the connection list.
 * While it reopens, `reopening` is true and the window shows the workspace (or, until the connection is known, an
 * empty window) instead of the connection list.
 */
@Service()
export class LastConnectionService {
  private readonly sessionState = inject(SessionStateService);
  private readonly ipc = inject(ConnectionsIpcService);
  private readonly preferences = inject(WorkspacePreferencesService);
  private readonly hooksReady = inject(SESSION_HOOKS_READY);
  private readonly lastId = new StoredPreference<string | null>(
    'oxbow.lastConnection',
    (stored) => stored,
  );
  /** Whether this launch already asked for the connection to open. */
  private startupTaken = false;
  private readonly reopeningState = signal(
    this.lastId.value() !== null && this.preferences.reopenLastConnection(),
  );
  private failure: StartupFailure | null = null;

  /** The window is opening the connection of last time; known at once, so the connection list never flashes. */
  readonly reopening = this.reopeningState.asReadonly();
  /** Set when the window's injector is destroyed, so a startup read that finishes later does nothing. */
  private destroyed = false;

  constructor() {
    inject(DestroyRef).onDestroy(() => (this.destroyed = true));
    this.sessionState.onConnected(async (connection) => this.lastId.set(connection.id));
  }

  /** Disconnect and Manage Connections: leaves like `SessionStateService.leave` and forgets the connection. */
  async disconnect(): Promise<void> {
    if (await this.sessionState.leave()) {
      this.lastId.set(null);
    }
  }

  /**
   * Opens the connection of last time at startup, showing its workspace while it connects. With none to reopen
   * (deleted since), or when it fails, the connection list shows; a failure with the error in that connection's form.
   */
  async reopen(): Promise<void> {
    const connection = await this.takeStartupConnection();
    if (connection === null) {
      this.finishReopening();
      return;
    }
    try {
      await this.sessionState.connect(connection, { showWorkspace: true });
      this.finishReopening();
    } catch (error) {
      this.finishReopening({ connection, error: toIpcError(error) });
    }
  }

  /** Ends the startup reopen; a failure is kept for the connection list to show in that connection's form. */
  finishReopening(failure: StartupFailure | null = null): void {
    this.failure = failure;
    this.reopeningState.set(false);
  }

  /** The startup failure, once: the connection list selects that connection and shows the error. */
  takeStartupFailure(): StartupFailure | null {
    const failure = this.failure;
    this.failure = null;
    return failure;
  }

  /**
   * The connection to open now that Oxbow started: the one of last time, once per launch, when Settings has it on and
   * it still exists. Resolves once its tabs can be reopened. Null otherwise, and when it cannot be read.
   */
  private async takeStartupConnection(): Promise<ConnectionConfig | null> {
    const id = this.lastId.value();
    if (this.startupTaken || id === null || !this.preferences.reopenLastConnection()) {
      this.startupTaken = true;
      return null;
    }
    this.startupTaken = true;
    // Reopening the tabs is a hook on connecting: wait until it is registered.
    const [, connections] = await Promise.all([this.hooksReady(), this.ipc.list().catch(() => [])]);
    if (this.destroyed) {
      return null;
    }
    return connections.find((connection) => connection.id === id) ?? null;
  }
}
