import { Component, computed, input } from '@angular/core';
import { FETCH_MORE_ROWS } from '@results/pages/fetch-more-rows';
import { MEMORY_LIMIT } from '@results/pages/memory-limit';
import { FetchMoreRun } from '@results/pages/models/fetch-more-run';
import { describeIpcError } from '@shared/errors/describe-ipc-error';

const NUMBER = new Intl.NumberFormat('en-US');

/**
 * What the status bar says about rows past the backend's cap: Fetch More and Fetch All while the statement
 * is paused there, the count and Stop while a fetch reads, and "Truncated" once the rest is out of reach.
 * A statement paused at the backend's memory limit says so next to the buttons, which read on once other
 * results are closed.
 * A sorted result that holds only part of its rows says that the sort covers the loaded rows only.
 */
@Component({
  selector: 'app-fetch-more',
  templateUrl: './fetch-more.component.html',
  styleUrl: './fetch-more.component.css',
})
export class FetchMoreComponent {
  readonly run = input.required<FetchMoreRun>();

  /** The status bar is narrow, so the button stays short and its tooltip says how many rows it reads. */
  private readonly stepTitle = `Fetch the next ${NUMBER.format(FETCH_MORE_ROWS)} rows`;
  private readonly memoryLimitTitle = `Stopped at the memory limit (${MEMORY_LIMIT}). Close other results, or use Run Again to File to export every row.`;
  private readonly bufferedLabel = computed(() => {
    const rows = this.run().rowsBuffered();
    return rows === null ? '' : `${NUMBER.format(rows)} rows`;
  });
  /** The rows are sorted, but more exist than were loaded: the sort does not cover them. */
  private readonly partialSort = computed(() => {
    const run = this.run();
    return run.sort().length > 0 && run.truncated();
  });
  private readonly partialSortTitle = computed(() => {
    const loaded = `The sort covers the ${this.bufferedLabel()} loaded so far.`;
    return this.run().canFetchMore()
      ? `${loaded} Fetch More or Fetch All sorts the new rows in with them.`
      : loaded;
  });
  private readonly errorText = computed(() => {
    const error = this.run().fetchMoreError();
    return error === undefined ? null : describeIpcError(error).title;
  });

  private fetchNext(): void {
    void this.run().fetchMore(FETCH_MORE_ROWS);
  }

  private fetchAll(): void {
    void this.run().fetchMore(null);
  }

  private stop(): void {
    void this.run().cancel();
  }
}
