import { DestroyRef, Service, inject, signal } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { AvailableUpdate } from '@updates/ipc/available-update';
import { DownloadProgress } from '@updates/ipc/download-progress';
import { UpdatesIpcService } from '@updates/ipc/updates-ipc.service';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { SessionStateService } from '@session/session-state.service';
import { UpdateState } from '@updates/models/update-state';

/** How often a running Oxbow looks for a new version, when the preference allows it. */
const CHECK_INTERVAL_MS = 24 * 60 * 60 * 1000;

/**
 * New versions in the main window: a check when the app starts and once a day (when Settings allows it), a check
 * from Oxbow > Check for Updates…, and Install and Restart, which downloads, leaves the workspace like Quit
 * (asking about unsaved edits, saving the queries) and restarts into the new version. Nothing is downloaded
 * before the user asks.
 */
@Service()
export class UpdatesService {
  private readonly ipc = inject(UpdatesIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly destroyRef = inject(DestroyRef);

  private readonly stateSignal = signal<UpdateState>({ kind: 'idle' });
  readonly state = this.stateSignal.asReadonly();

  /** Starts the automatic checks. The preference is read every time, since Settings is another window. */
  start(): void {
    void this.checkInBackground();
    const timer = setInterval(() => void this.checkInBackground(), CHECK_INTERVAL_MS);
    this.destroyRef.onDestroy(() => clearInterval(timer));
  }

  /** Oxbow > Check for Updates…: says what it found, including that there is nothing new or that it failed. */
  async checkNow(): Promise<void> {
    const state = this.stateSignal();
    if (state.kind === 'checking' || this.busyWith(state) !== null) {
      return;
    }
    this.stateSignal.set({ kind: 'checking' });
    try {
      const update = await this.ipc.check();
      this.stateSignal.set(update === null ? { kind: 'upToDate' } : { kind: 'available', update });
    } catch (error) {
      this.stateSignal.set({ kind: 'failed', update: null, error: describeIpcError(toIpcError(error)) });
    }
  }

  /**
   * Downloads the update (when not done yet), leaves the workspace and installs, which restarts the app. If the
   * user keeps unsaved edits, the downloaded update waits as `ready`.
   */
  async install(): Promise<void> {
    const state = this.stateSignal();
    const update = this.pendingUpdate(state);
    if (update === null) {
      return;
    }
    if (state.kind !== 'ready' && !(await this.download(update))) {
      return;
    }
    if (this.sessionState.connected() && !(await this.sessionState.leave())) {
      this.stateSignal.set({ kind: 'ready', update });
      return;
    }
    this.stateSignal.set({ kind: 'installing', update });
    try {
      await this.ipc.install();
    } catch (error) {
      this.stateSignal.set({ kind: 'failed', update, error: describeIpcError(toIpcError(error)) });
    }
  }

  /** Try Again after a failure: the step that failed, from where it stopped. */
  retry(): Promise<void> {
    const state = this.stateSignal();
    if (state.kind !== 'failed') {
      return Promise.resolve();
    }
    return state.update === null ? this.checkNow() : this.install();
  }

  /** Later, or OK: hides the notice until the next check finds the update again. */
  dismiss(): void {
    if (this.busyWith(this.stateSignal()) !== null) {
      return;
    }
    this.stateSignal.set({ kind: 'idle' });
  }

  private async checkInBackground(): Promise<void> {
    if (this.stateSignal().kind !== 'idle') {
      return;
    }
    try {
      const preferences = await this.ipc.preferences();
      if (!preferences.checkAutomatically) {
        return;
      }
      const update = await this.ipc.check();
      // A check from the menu may have started meanwhile; it reports by itself.
      if (update !== null && this.stateSignal().kind === 'idle') {
        this.stateSignal.set({ kind: 'available', update });
      }
    } catch {
      // Offline, or outside the Tauri window: an automatic check says nothing. The backend logs why.
    }
  }

  private async download(update: AvailableUpdate): Promise<boolean> {
    this.stateSignal.set({ kind: 'downloading', update, fraction: 0 });
    try {
      await this.ipc.download((progress) =>
        this.stateSignal.set({ kind: 'downloading', update, fraction: fractionOf(progress) }),
      );
      return true;
    } catch (error) {
      this.stateSignal.set({ kind: 'failed', update, error: describeIpcError(toIpcError(error)) });
      return false;
    }
  }

  /** The update a click on Install and Restart works on, or null when there is none to act on. */
  private pendingUpdate(state: UpdateState): AvailableUpdate | null {
    switch (state.kind) {
      case 'available':
      case 'ready':
      case 'failed':
        return state.update;
      default:
        return null;
    }
  }

  /** The update being downloaded or installed right now, which no other click may interrupt. */
  private busyWith(state: UpdateState): AvailableUpdate | null {
    return state.kind === 'downloading' || state.kind === 'installing' ? state.update : null;
  }
}

function fractionOf(progress: DownloadProgress): number | null {
  if (progress.total === null || progress.total === 0) {
    return null;
  }
  return Math.min(progress.downloaded / progress.total, 1);
}
