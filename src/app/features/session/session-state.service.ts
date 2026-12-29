import { Service, computed, inject, signal } from '@angular/core';
import { ConnectionsStoreService } from '@connections/connections-store.service';
import { ConnectionsIpcService } from '@connections/ipc/connections-ipc.service';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { TabsService } from '@tabs/tabs.service';
import { ActiveSession } from '@session/models/active-session';
import {
  ConnectedHook,
  ConnectReason,
  LeaveCheck,
  LeavingHook,
  OpeningHook,
  SessionClosedHook,
} from '@session/models/workspace-hooks';
import { runHooks } from './run-hooks';

/**
 * What the window is connected to: the active connection, its session id and the session's time zone. Every
 * feature reads `sessionId()` from here to call `SessionsIpcService`.
 */
@Service()
export class SessionStateService {
  private readonly sessions = inject(SessionsIpcService);
  private readonly connectionsIpc = inject(ConnectionsIpcService);
  private readonly connectionsStore = inject(ConnectionsStoreService);
  private readonly tabs = inject(TabsService);

  private readonly session = signal<ActiveSession | null>(null);
  private readonly zone = signal<string | null>(null);
  private readonly pendingId = signal<string | null>(null);
  private readonly pendingTarget = signal<string | null>(null);
  /** The connection the workspace already shows while its session opens (`connect` with `showWorkspace`). */
  private readonly opening = signal<ConnectionConfig | null>(null);
  private readonly openingHooks: OpeningHook[] = [];
  private readonly connectedHooks: ConnectedHook[] = [];
  private readonly leavingHooks: LeavingHook[] = [];
  private readonly closedHooks: SessionClosedHook[] = [];
  private readonly leaveChecks: LeaveCheck[] = [];

  /** The active connection, or the one the workspace shows while it opens. */
  readonly connection = computed(() => this.session()?.connection ?? this.opening());
  readonly sessionId = computed(() => this.session()?.sessionId ?? null);
  readonly connected = computed(() => this.session() !== null);
  /**
   * Whether the window shows the workspace: connected, or showing a connection whose session is still opening.
   * Until `connected`, there is no `sessionId` to run or browse on.
   */
  readonly inWorkspace = computed(() => this.connection() !== null);
  /** Whether the active connection is read only: the grid, the diagram and Import Data do not edit. */
  readonly readOnly = computed(() => this.session()?.connection.readOnly ?? false);
  /** The zone zoned timestamps are shown in; null when the session has none or it is not known yet. */
  readonly timeZone = this.zone.asReadonly();
  /** The id of the connection being opened, while `connect` runs. */
  readonly connectingId = this.pendingId.asReadonly();
  /** What `connect` or `switchDatabase` is opening, by name (a connection or a database), while it runs. */
  readonly switchingTo = this.pendingTarget.asReadonly();

  /**
   * Opens a session on `connection` and makes it the active one, closing the previous session, then runs the
   * `onConnected` hooks (they reopen the tabs of last time). Rejects with the `IpcError` of `SessionsIpcService.open`;
   * the time zone is best effort and stays null if it cannot be read.
   *
   * With `showWorkspace` and no session open (the startup reopen), the workspace shows the connection at once
   * and the `onOpening` hooks reopen its tabs while the session opens. If it fails, the workspace closes again.
   * Disconnecting meanwhile abandons it: the session that opens is closed and nothing changes.
   */
  async connect(connection: ConnectionConfig, { showWorkspace = false } = {}): Promise<void> {
    if (this.pendingId() !== null) {
      return;
    }
    this.pendingId.set(connection.id);
    this.pendingTarget.set(connection.name);
    const early = showWorkspace && this.session() === null;
    try {
      if (early) {
        this.opening.set(connection);
      }
      // The tabs come back while the session opens, not after.
      const reopening = early ? runHooks(this.openingHooks, connection) : Promise.resolve();
      const sessionId = await this.sessions.open(connection.id).catch(async (error: unknown) => {
        await reopening;
        if (early && this.opening() === connection) {
          await this.closeOpening();
        }
        throw error;
      });
      const opened = await this.withDetectedEngine(connection);
      const timeZone = await this.sessions.sessionTimeZone(sessionId).catch(() => null);
      await reopening;
      if (early && this.opening() !== connection) {
        void this.sessions.close(sessionId).catch(() => undefined);
        return;
      }
      // Straight from the old session to the new one, as `switchDatabase` does: going through "disconnected"
      // would show the start screen for a moment and build the whole workspace again.
      const oldId = this.sessionId();
      if (oldId !== null) {
        await runHooks(this.leavingHooks, undefined);
        this.tabs.reset();
        this.sessionClosed(oldId);
      }
      this.zone.set(timeZone);
      this.session.set({ connection: opened, sessionId });
      if (oldId !== null) {
        void this.sessions.close(oldId).catch(() => undefined);
      }
      await this.runConnected(opened, 'connect');
    } finally {
      this.opening.set(null);
      this.pendingId.set(null);
      this.pendingTarget.set(null);
    }
  }

  /** Closes the workspace shown for a connection that did not open, saving what its tabs were editing first. */
  private async closeOpening(): Promise<void> {
    await runHooks(this.leavingHooks, undefined);
    this.opening.set(null);
    this.tabs.reset();
  }

  /**
   * The backend saves the engine the server turned out to be (a MySQL connection can be MariaDB). Reads it back,
   * so the window shows the right name and uses the right dialect, and refreshes the list when it changed.
   * Best effort: `connection` as given when the saved one cannot be read.
   */
  private async withDetectedEngine(connection: ConnectionConfig): Promise<ConnectionConfig> {
    const saved = await this.connectionsIpc
      .list()
      .then((all) => all.find((candidate) => candidate.id === connection.id))
      .catch(() => undefined);
    if (saved === undefined || saved.engine === connection.engine) {
      return connection;
    }
    this.connectionsStore.retry();
    return { ...connection, engine: saved.engine };
  }

  /**
   * Moves the window to another saved connection: asks first when a table tab has unsaved grid edits (as
   * `leave` does), then connects. The current workspace stays untouched if the user cancels or the connection
   * fails (rejects with the `IpcError` of `connect`). Resolves whether it switched.
   */
  async switchConnection(connection: ConnectionConfig): Promise<boolean> {
    if (connection.id === this.connection()?.id || this.pendingId() !== null) {
      return false;
    }
    if (!(await this.confirmLeave())) {
      return false;
    }
    await this.connect(connection);
    return true;
  }

  /**
   * Moves the workspace to another database of the same connection. The tabs are closed (queries being edited
   * are saved first) and the `onConnected` hooks run again with reason `switch`, which reopens the saved
   * queries but not the table tabs, since those tables may not exist in the other database. A table tab with
   * unsaved grid edits makes the window ask first. Resolves whether it switched; rejects with the `IpcError` of
   * `SessionsIpcService.switchDatabase`, leaving the workspace as it was.
   */
  async switchDatabase(database: string): Promise<boolean> {
    const connection = this.connection();
    const oldId = this.sessionId();
    if (connection === null || oldId === null || this.pendingId() !== null) {
      return false;
    }
    if (!(await this.confirmLeave())) {
      return false;
    }
    this.pendingId.set(connection.id);
    this.pendingTarget.set(database);
    try {
      // The backend closes the old session and frees its results.
      const sessionId = await this.sessions.switchDatabase(oldId, database);
      const timeZone = await this.sessions.sessionTimeZone(sessionId).catch(() => null);
      await runHooks(this.leavingHooks, undefined);
      this.tabs.reset();
      this.sessionClosed(oldId);
      this.zone.set(timeZone);
      this.session.set({ connection, sessionId });
      await this.runConnected(connection, 'switch');
      return true;
    } finally {
      this.pendingId.set(null);
      this.pendingTarget.set(null);
    }
  }

  private async runConnected(connection: ConnectionConfig, reason: ConnectReason): Promise<void> {
    await Promise.allSettled(this.connectedHooks.map((hook) => hook(connection, reason)));
  }

  /**
   * The Disconnect button: asks first when a table tab has unsaved grid edits, then disconnects. Resolves whether
   * it left.
   */
  async leave(): Promise<boolean> {
    if (!(await this.confirmLeave())) {
      return false;
    }
    await this.disconnect();
    return true;
  }

  /** Leaves the workspace and closes its session; a session the backend already dropped is fine. */
  async disconnect(): Promise<void> {
    if (this.opening() !== null) {
      // The connect in progress sees it was abandoned and closes the session it opens.
      await this.closeOpening();
      return;
    }
    if (this.connected()) {
      await runHooks(this.leavingHooks, undefined);
    }
    const sessionId = this.sessionId();
    this.session.set(null);
    this.zone.set(null);
    this.tabs.reset();
    if (sessionId === null) {
      return;
    }
    this.sessionClosed(sessionId);
    await this.sessions.close(sessionId).catch(() => undefined);
  }

  /**
   * Before leaving the session (disconnecting, switching connection or database, quitting): asks about the tabs'
   * unsaved changes, then runs the `onBeforeLeave` checks one by one. Resolves whether the window may leave.
   */
  private async confirmLeave(): Promise<boolean> {
    if (!(await this.tabs.confirmDiscard())) {
      return false;
    }
    for (const check of this.leaveChecks) {
      if (!(await check())) {
        return false;
      }
    }
    return true;
  }

  /** Registers a question to ask before the session is left (the open transaction); it can keep the window here. */
  onBeforeLeave(check: LeaveCheck): void {
    this.leaveChecks.push(check);
  }

  /** Registers work to do when the workspace shows a connection that is still opening (reopening its tabs). */
  onOpening(hook: OpeningHook): void {
    this.openingHooks.push(hook);
  }

  /**
   * Registers work to do right after a connection opens (reopening its tabs). A hook that fails is ignored:
   * the workspace still opens.
   */
  onConnected(hook: ConnectedHook): void {
    this.connectedHooks.push(hook);
  }

  /**
   * Registers work to finish before the connection is left, while its session and tabs still exist (saving
   * the queries being edited). A hook that fails is ignored: leaving is never blocked.
   */
  onLeaving(hook: LeavingHook): void {
    this.leavingHooks.push(hook);
  }

  /** Registers work to do once a session is gone, such as forgetting what was kept for it. */
  onSessionClosed(hook: SessionClosedHook): void {
    this.closedHooks.push(hook);
  }

  private sessionClosed(sessionId: string): void {
    for (const hook of this.closedHooks) {
      hook(sessionId);
    }
  }

  /** Called with `QuerySummary.timeZone` after each statement, since `SET TIME ZONE` can change it. */
  updateTimeZone(timeZone: string | null): void {
    this.zone.set(timeZone);
  }
}
