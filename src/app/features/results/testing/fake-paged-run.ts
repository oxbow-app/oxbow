import { computed, signal } from '@angular/core';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { SortKey } from '@core/ipc/common/sort-key';
import { QueryRunStatus } from '@core/ipc/sessions/run/query-run-status';
import { PagedRun } from '@results/pages/models/paged-run';

/**
 * A `QueryRun`-like object for page-control tests: writable state plus the navigation methods, which record
 * their calls instead of loading pages.
 */
export class FakePagedRun implements PagedRun {
  readonly statusState = signal<QueryRunStatus>('succeeded');
  readonly offsetState = signal(0);
  readonly sizeState = signal(100);
  readonly rowsOnPage = signal(100);
  /** Rows the backend buffered; `null` stands for a table browse. */
  readonly bufferedState = signal<number | null>(1234);
  /** For a browse: whether the backend reported more rows after this page. */
  readonly hasMore = signal(true);
  readonly truncatedState = signal(false);
  readonly canFetchMoreState = signal(false);
  readonly atMemoryLimitState = signal(false);
  readonly fetchingMoreState = signal(false);
  readonly fetchMoreErrorState = signal<IpcError | undefined>(undefined);
  readonly sortState = signal<readonly SortKey[]>([]);
  readonly loadingState = signal(false);
  readonly pageErrorState = signal<IpcError | undefined>(undefined);
  readonly calls: string[] = [];

  readonly status = this.statusState.asReadonly();
  readonly pageSize = this.sizeState.asReadonly();
  readonly rowsBuffered = this.bufferedState.asReadonly();
  readonly truncated = this.truncatedState.asReadonly();
  readonly canFetchMore = this.canFetchMoreState.asReadonly();
  readonly atMemoryLimit = this.atMemoryLimitState.asReadonly();
  readonly fetchingMore = this.fetchingMoreState.asReadonly();
  readonly fetchMoreError = this.fetchMoreErrorState.asReadonly();
  readonly sort = this.sortState.asReadonly();
  readonly loadingPage = this.loadingState.asReadonly();
  readonly pageError = this.pageErrorState.asReadonly();
  readonly pageIndex = computed(() => Math.floor(this.offsetState() / this.sizeState()));
  readonly pageCount = computed<number | null>(() => {
    const buffered = this.bufferedState();
    if (buffered !== null) {
      return this.statusState() === 'succeeded'
        ? Math.max(1, Math.ceil(buffered / this.sizeState()))
        : null;
    }
    return this.hasMore() ? null : this.pageIndex() + 1;
  });
  readonly hasPrevious = computed(() => this.offsetState() > 0);
  readonly hasNext = computed(() => {
    const buffered = this.bufferedState();
    return buffered === null ? this.hasMore() : this.offsetState() + this.sizeState() < buffered;
  });
  readonly rangeStart = computed(() => (this.rowsOnPage() === 0 ? 0 : this.offsetState() + 1));
  readonly rangeEnd = computed(() =>
    this.rowsOnPage() === 0 ? 0 : this.offsetState() + this.rowsOnPage(),
  );

  nextPage(): Promise<void> {
    this.calls.push('next');
    return Promise.resolve();
  }

  previousPage(): Promise<void> {
    this.calls.push('previous');
    return Promise.resolve();
  }

  goToPage(index: number, totalRows?: number): Promise<void> {
    this.calls.push(totalRows === undefined ? `goTo:${index}` : `goTo:${index} of ${totalRows}`);
    return Promise.resolve();
  }

  setPageSize(size: number): Promise<void> {
    this.calls.push(`size:${size}`);
    return Promise.resolve();
  }

  fetchMore(rows: number | null): Promise<void> {
    this.calls.push(`fetchMore:${rows ?? 'all'}`);
    return Promise.resolve();
  }

  cancel(): Promise<void> {
    this.calls.push('cancel');
    return Promise.resolve();
  }
}
