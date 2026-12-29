import { computed, signal } from '@angular/core';
import { TableRef } from '@core/ipc/common/table-ref';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { RowCountState } from '@table-tabs/models/row-count-state';
import { TableRowCounterContext } from '@table-tabs/models/table-row-counter-context';

const IDLE: RowCountState = { status: 'idle' };

/**
 * How many rows a table tab's view holds: the exact count, which only the user starts (it reads the whole
 * table). The count runs on its own connection, so pages keep loading meanwhile; Stop cancels it on the
 * server. A filter change drops it, and the tab's own saves that add or delete rows count again.
 */
export class TableRowCounter {
  private readonly countState = signal<RowCountState>(IDLE);

  readonly state = this.countState.asReadonly();
  readonly counting = computed(() => this.countState().status === 'counting');
  /** The exact count once known; while it is being refreshed, the previous one. */
  readonly rows = computed(() => {
    const state = this.countState();
    if (state.status === 'counted') {
      return state.rows;
    }
    return state.status === 'counting' ? state.previous : null;
  });

  constructor(
    private readonly table: TableRef,
    private readonly context: TableRowCounterContext,
  ) {}

  /** Counts the rows the view's filter matches. Ignored while a count runs. */
  count(): Promise<void> {
    if (this.counting()) {
      return Promise.resolve();
    }
    return this.start();
  }

  /** Stops the running count on the server; the previous count, if any, stays. */
  async cancel(): Promise<void> {
    const state = this.countState();
    if (state.status !== 'counting') {
      return;
    }
    await this.context.ipc.cancelRowCount(state.countId).catch(() => undefined);
  }

  /** The view's filter changed: the count no longer applies. A running one is stopped. */
  reset(): void {
    void this.cancel();
    this.countState.set(IDLE);
  }

  /** The tab saved rows it added or deleted: a count already shown (or under way) is counted again. */
  refresh(): void {
    const status = this.countState().status;
    if (status !== 'counted' && status !== 'counting') {
      return;
    }
    void this.cancel();
    void this.start();
  }

  private async start(): Promise<void> {
    const sessionId = this.context.sessionId();
    if (sessionId === null) {
      return;
    }
    const countId = this.context.newCountId();
    const previous = this.rows();
    this.countState.set({ status: 'counting', countId, previous });
    try {
      const count = await this.context.ipc.countRows(
        sessionId,
        countId,
        this.table.schema ?? '',
        this.table.table,
        this.context.view(),
      );
      this.settle(countId, { status: 'counted', rows: count.rows });
    } catch (failure) {
      const error = toIpcError(failure);
      if (error.kind !== 'cancelled') {
        this.settle(countId, { status: 'failed', error });
        return;
      }
      this.settle(countId, previous === null ? IDLE : { status: 'counted', rows: previous });
    }
  }

  /** Takes the outcome of count `countId`, unless a reset or a newer count replaced it. */
  private settle(countId: string, outcome: RowCountState): void {
    const state = this.countState();
    if (state.status !== 'counting' || state.countId !== countId) {
      return;
    }
    this.countState.set(outcome);
  }
}
