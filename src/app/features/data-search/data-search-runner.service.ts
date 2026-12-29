import { DestroyRef, Injectable, computed, inject, signal } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { DataSearchIpcService } from '@data-search/ipc/data-search-ipc.service';
import { SearchEvent } from '@data-search/ipc/search-event';
import { SearchRequest } from '@data-search/ipc/search-request';
import { SearchMatch, SearchSkip } from '@data-search/models/search-findings';
import { SearchRun } from '@data-search/models/search-run';

/**
 * One Search Data tab's search: where it is, and the tables found and skipped so far, which stay after it
 * ends until the next search starts. Provided by the tab, which stops a running search when it closes.
 */
@Injectable()
export class DataSearchRunnerService {
  private readonly ipc = inject(DataSearchIpcService);

  private readonly runState = signal<SearchRun>({ kind: 'idle' });
  private readonly matchList = signal<readonly SearchMatch[]>([]);
  private readonly skipList = signal<readonly SearchSkip[]>([]);

  readonly run = this.runState.asReadonly();
  readonly matches = this.matchList.asReadonly();
  readonly skips = this.skipList.asReadonly();
  readonly running = computed(() => this.runState().kind === 'running');

  constructor() {
    inject(DestroyRef).onDestroy(() => this.stop());
  }

  /** Starts a search on a connection opened like `sessionId`'s; one already running is stopped first. */
  async start(sessionId: string, request: SearchRequest): Promise<void> {
    this.stop();
    const searchId = crypto.randomUUID();
    this.matchList.set([]);
    this.skipList.set([]);
    this.runState.set({ kind: 'running', searchId, progress: null, stopping: false });
    try {
      const summary = await this.ipc.search(sessionId, searchId, request, (event) =>
        this.take(searchId, event),
      );
      this.settle(searchId, { kind: 'done', summary });
    } catch (error) {
      this.settle(searchId, { kind: 'failed', error: toIpcError(error) });
    }
  }

  /** Stops the running search; what it found so far stays. */
  stop(): void {
    const run = this.runState();
    if (run.kind !== 'running' || run.stopping) {
      return;
    }
    this.runState.set({ ...run, stopping: true });
    void this.ipc.stop(run.searchId).catch(() => undefined);
  }

  private take(searchId: string, event: SearchEvent): void {
    if (!this.isCurrent(searchId)) {
      return;
    }
    switch (event.kind) {
      case 'searching': {
        const { table, index, total } = event;
        this.runState.update((run) =>
          run.kind === 'running' ? { ...run, progress: { table, index, total } } : run,
        );
        return;
      }
      case 'matched': {
        const { table, rows, more, filter } = event;
        this.matchList.update((matches) => [...matches, { table, rows, more, filter }]);
        return;
      }
      case 'skipped': {
        const { table, reason } = event;
        this.skipList.update((skips) => [...skips, { table, reason }]);
        return;
      }
    }
  }

  /** Ends the run `searchId`, unless a newer search took its place. */
  private settle(searchId: string, run: SearchRun): void {
    if (this.isCurrent(searchId)) {
      this.runState.set(run);
    }
  }

  private isCurrent(searchId: string): boolean {
    const run = this.runState();
    return run.kind === 'running' && run.searchId === searchId;
  }
}
