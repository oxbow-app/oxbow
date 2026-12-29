import { computed, signal } from '@angular/core';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { ColumnSource } from '@core/ipc/sessions/run/column-source';
import { DEFAULT_PAGE_SIZE } from '@core/ipc/sessions/browse/default-page-size';
import { MAX_PAGE_SIZE } from '@core/ipc/sessions/browse/max-page-size';
import { PageLoader } from '@core/ipc/sessions/browse/page-loader';
import { QueryEvent, StartedRun } from './query-run-start';
import { QueryRunStart } from '@core/ipc/sessions/run/query-run-start';
import { QueryRunStatus } from '@core/ipc/sessions/run/query-run-status';
import { QuerySummary } from '@core/ipc/sessions/run/query-summary';
import { Row } from '@core/ipc/common/row';
import { MoreFetcher } from '@core/ipc/sessions/run/more-fetcher';
import { EditTarget } from '@core/ipc/sessions/run/edit-target';
import { ResultSorter } from '@core/ipc/sessions/run/result-sorter';
import { SortKey } from '@core/ipc/common/sort-key';

/**
 * One statement run, as read-only signals, holding at most one page of rows.
 *
 * The first page streams in while the statement runs; the rest of an editor query buffers in Rust (up to
 * the backend's cap) and a table browse is queried again per page. Both are reached through the same
 * navigation methods, so the UI treats them alike. Pages are 0-based here (`pageIndex`, `goToPage`);
 * `rangeStart`/`rangeEnd` are the 1-based row numbers shown ("1-100").
 *
 * An editor query's buffered rows can be sorted in memory with `sortBy`; a table browse is sorted by the
 * database instead, through a new browse.
 *
 * Call `dispose()` when the run is closed or replaced, so the backend frees its buffered result.
 */
export class QueryRun {
  private readonly columnsState = signal<ColumnMeta[]>([]);
  private readonly rowsState = signal<Row[]>([]);
  private readonly statusState = signal<QueryRunStatus>('running');
  private readonly summaryState = signal<QuerySummary | undefined>(undefined);
  private readonly errorState = signal<IpcError | undefined>(undefined);
  private readonly pageSizeState = signal(DEFAULT_PAGE_SIZE);
  private readonly pageOffsetState = signal(0);
  private readonly rowsBufferedState = signal<number | null>(0);
  private readonly truncatedState = signal(false);
  private readonly atMemoryLimitState = signal(false);
  private readonly fetcherState = signal<MoreFetcher | null>(null);
  private readonly fetchingMoreState = signal(false);
  private readonly fetchMoreErrorState = signal<IpcError | undefined>(undefined);
  private readonly sorterState = signal<ResultSorter | null>(null);
  private readonly sortState = signal<readonly SortKey[]>([]);
  private readonly sortingState = signal(false);
  private readonly hasMoreState = signal(false);
  private readonly stableOrderState = signal<boolean | null>(null);
  private readonly keyColumnsState = signal<string[]>([]);
  private readonly editableState = signal(false);
  private readonly editTargetState = signal<EditTarget | null>(null);
  private readonly columnSourcesState = signal<readonly (ColumnSource | null)[]>([]);
  private readonly resultIdState = signal<string | null>(null);
  private readonly changedSchemaState = signal(false);
  private readonly bufferedState = signal(true);
  private readonly loadingPageState = signal(false);
  private readonly pageErrorState = signal<IpcError | undefined>(undefined);
  /** The command's result, held until the first page it counts has arrived. */
  private pendingStart: StartedRun | undefined;
  private loader: PageLoader | undefined;
  private disposed = false;
  /** Bumped per page request, so an answer to a superseded request is dropped. */
  private pageRequest = 0;
  /** Bumped per sort request, for the same reason. */
  private sortRequest = 0;
  private settle: () => void = () => undefined;

  readonly columns = this.columnsState.asReadonly();
  /** Set once the statement succeeded, when it changed the schema (DDL). */
  readonly changedSchema = this.changedSchemaState.asReadonly();
  /** The rows of the current page only. */
  readonly rows = this.rowsState.asReadonly();
  readonly status = this.statusState.asReadonly();
  /** Set once the statement succeeded and its first page arrived. */
  readonly summary = this.summaryState.asReadonly();
  /** Set when the statement failed or was cancelled. */
  readonly error = this.errorState.asReadonly();
  /** Set when moving to another page failed; the previous page stays shown. */
  readonly pageError = this.pageErrorState.asReadonly();
  readonly pageSize = this.pageSizeState.asReadonly();
  /** Row offset (0-based) of the first row of the current page. */
  readonly pageOffset = this.pageOffsetState.asReadonly();
  /** Rows the backend holds in memory (grows while the statement runs); null for a table browse. */
  readonly rowsBuffered = this.rowsBufferedState.asReadonly();
  /** More rows exist than the backend buffered. */
  readonly truncated = this.truncatedState.asReadonly();
  /**
   * The statement paused because buffered results reached the backend's shared memory budget; a fetch reads
   * nothing more until other results are closed.
   */
  readonly atMemoryLimit = this.atMemoryLimitState.asReadonly();
  /** The statement is paused at the backend's cap with more rows to give: `fetchMore` reads on. */
  readonly canFetchMore = computed(() => this.fetcherState() !== null);
  /** While `fetchMore` reads; `cancel` stops it and keeps what it read. */
  readonly fetchingMore = this.fetchingMoreState.asReadonly();
  /** Set when the last `fetchMore` failed; the rows read before stay. */
  readonly fetchMoreError = this.fetchMoreErrorState.asReadonly();
  /** Whether `sortBy` can sort the rows: an editor result, once it succeeded. */
  readonly sortable = computed(() => this.sorterState() !== null);
  /** The sort `sortBy` applied to the buffered rows; empty for the order the database returned. */
  readonly sort = this.sortState.asReadonly();
  /** While the backend sorts the buffered rows. */
  readonly sorting = this.sortingState.asReadonly();
  /** False when a browsed table has no primary key, so its pages may shift; null for editor queries. */
  readonly stableOrder = this.stableOrderState.asReadonly();
  /** Primary key columns of a browsed table, which grid edits use to find a row; empty for editor queries. */
  readonly keyColumns = this.keyColumnsState.asReadonly();
  /** Whether the grid may edit the rows: a browsed table with a primary key, or an editor result of one table. */
  readonly editable = this.editableState.asReadonly();
  /** Where an editor result's edits go; null for a table browse and a read-only result. */
  readonly editTarget = this.editTargetState.asReadonly();
  /** The table column each result column reads; empty for a table browse and until it succeeded. */
  readonly columnSources = this.columnSourcesState.asReadonly();
  /** The backend's buffered result, which exports read from; null for a table browse and until it succeeded. */
  readonly resultId = this.resultIdState.asReadonly();
  readonly loadingPage = this.loadingPageState.asReadonly();
  /** Resolves (never rejects) once `status` leaves `running`. */
  readonly finished: Promise<void>;

  readonly pageIndex = computed(() => Math.floor(this.pageOffsetState() / this.pageSizeState()));
  /** Exact for a buffered result once it finished; for a browse it is only known on the last page. */
  readonly pageCount = computed<number | null>(() => {
    if (this.bufferedState()) {
      const buffered = this.rowsBufferedState();
      if (this.statusState() !== 'succeeded' || buffered === null) {
        return null;
      }
      return Math.max(1, Math.ceil(buffered / this.pageSizeState()));
    }
    return this.hasMoreState() ? null : this.pageIndex() + 1;
  });
  readonly hasPrevious = computed(() => this.pageOffsetState() > 0);
  readonly hasNext = computed(() => {
    if (this.statusState() !== 'succeeded') {
      return false;
    }
    const buffered = this.rowsBufferedState();
    if (this.bufferedState() && buffered !== null) {
      return this.pageOffsetState() + this.pageSizeState() < buffered;
    }
    return this.hasMoreState();
  });
  /** 1-based number of the first row shown; 0 when the page is empty. */
  readonly rangeStart = computed(() =>
    this.rowsState().length === 0 ? 0 : this.pageOffsetState() + 1,
  );
  /** 1-based number of the last row shown; 0 when the page is empty. */
  readonly rangeEnd = computed(() =>
    this.rowsState().length === 0 ? 0 : this.pageOffsetState() + this.rowsState().length,
  );

  constructor(
    start: QueryRunStart,
    private readonly requestCancel: () => Promise<void>,
  ) {
    this.finished = new Promise((resolve) => (this.settle = resolve));
    start((event) => this.receive(event)).then(
      (started) => this.succeed(started),
      (rejection: unknown) => this.fail(toIpcError(rejection)),
    );
  }

  /** Asks the server to stop the statement; the run then ends as `cancelled`. */
  cancel(): Promise<void> {
    return this.requestCancel();
  }

  /**
   * Shows the next page. Ignored while a page is loading: the offset still points at the shown page, so a
   * quick second click would ask for the same page again and move one page instead of two.
   */
  nextPage(): Promise<void> {
    if (!this.hasNext() || this.loadingPageState()) {
      return Promise.resolve();
    }
    return this.loadAt(this.pageOffsetState() + this.pageSizeState(), this.pageSizeState());
  }

  /** Shows the previous page; ignored while a page is loading, as `nextPage` is. */
  previousPage(): Promise<void> {
    if (!this.hasPrevious() || this.loadingPageState()) {
      return Promise.resolve();
    }
    const offset = Math.max(0, this.pageOffsetState() - this.pageSizeState());
    return this.loadAt(offset, this.pageSizeState());
  }

  /**
   * Shows the page with this 0-based index. Resolves without doing anything for an index out of range.
   * `totalRows` is the exact row count when the caller has one, so a table browse reads its last page from
   * the end instead of by OFFSET.
   */
  goToPage(index: number, totalRows?: number): Promise<void> {
    const count = this.pageCount();
    const outOfRange = !Number.isInteger(index) || index < 0 || (count !== null && index >= count);
    if (outOfRange || this.statusState() !== 'succeeded') {
      return Promise.resolve();
    }
    return this.loadAt(index * this.pageSizeState(), this.pageSizeState(), totalRows);
  }

  /**
   * Changes the rows per page (clamped to 1 to 500) and shows the page that holds the current first row.
   */
  setPageSize(size: number): Promise<void> {
    if (!Number.isFinite(size) || this.statusState() !== 'succeeded') {
      return Promise.resolve();
    }
    const next = Math.min(MAX_PAGE_SIZE, Math.max(1, Math.floor(size)));
    const offset = Math.floor(this.pageOffsetState() / next) * next;
    return this.loadAt(offset, next);
  }

  /**
   * Reads on from a statement paused at the backend's cap: `rows` more, or every remaining row when null.
   * The row count grows while they arrive, and the page shown is reloaded when it was the short last one.
   * Ignored while a fetch or a page load is under way.
   */
  async fetchMore(rows: number | null): Promise<void> {
    const fetcher = this.fetcherState();
    const busy = this.fetchingMoreState() || this.loadingPageState() || this.sortingState();
    if (fetcher === null || busy || this.disposed) {
      return;
    }
    this.fetchingMoreState.set(true);
    this.fetchMoreErrorState.set(undefined);
    const shownWasShort = this.rowsState().length < this.pageSizeState();
    try {
      const result = await fetcher(rows, (buffered) => this.rowsBufferedState.set(buffered));
      this.rowsBufferedState.set(result.rowsBuffered);
      this.truncatedState.set(result.truncated);
      this.atMemoryLimitState.set(result.atMemoryLimit);
      if (!result.canFetchMore) {
        this.fetcherState.set(null);
      }
    } catch (rejection) {
      this.fetchMoreErrorState.set(toIpcError(rejection));
    } finally {
      this.fetchingMoreState.set(false);
    }
    // The backend sorts a sorted result again with the new rows, which can change the page shown.
    if (shownWasShort || this.sortState().length > 0) {
      await this.loadAt(this.pageOffsetState(), this.pageSizeState());
    }
  }

  /**
   * Sorts an editor result's buffered rows (in the backend, in memory) and shows the first page in that
   * order; an empty sort brings back the order the database returned. Only the rows loaded so far are
   * sorted: when the statement is paused at the cap, a later `fetchMore` sorts its rows in with them.
   * Ignored for a table browse, while the statement runs or a fetch reads, and after `dispose`. A failed sort
   * keeps the order and the page shown, and sets `pageError`.
   */
  async sortBy(sort: SortKey[]): Promise<void> {
    const sorter = this.sorterState();
    const busy = this.statusState() !== 'succeeded' || this.fetchingMoreState();
    if (sorter === null || busy || this.disposed) {
      return;
    }
    const request = ++this.sortRequest;
    this.sortingState.set(true);
    this.pageErrorState.set(undefined);
    let applied: SortKey[];
    try {
      applied = await sorter(sort);
    } catch (rejection) {
      if (request === this.sortRequest) {
        this.pageErrorState.set(toIpcError(rejection));
      }
      return;
    } finally {
      if (request === this.sortRequest) {
        this.sortingState.set(false);
      }
    }
    if (request !== this.sortRequest || this.disposed) {
      return;
    }
    this.sortState.set(applied);
    await this.loadAt(0, this.pageSizeState());
  }

  /** Frees the backend's buffered result. Call it when the run is closed or replaced; safe to repeat. */
  dispose(): Promise<void> {
    this.disposed = true;
    this.pageRequest++;
    return this.loader?.release() ?? Promise.resolve();
  }

  private receive(event: QueryEvent): void {
    if (event.kind === 'columns') {
      this.columnsState.set(event.columns);
      return;
    }
    if (event.kind === 'progress') {
      this.rowsBufferedState.set(event.bufferedRows);
      return;
    }
    this.rowsState.update((rows) => [...rows, ...event.rows]);
    this.completeWhenFirstPageArrived();
  }

  private succeed(started: StartedRun): void {
    this.loader = started.loader;
    if (this.disposed) {
      started.loader.release().catch(() => undefined);
    }
    this.pendingStart = started;
    this.completeWhenFirstPageArrived();
  }

  private fail(error: IpcError): void {
    this.errorState.set(error);
    this.statusState.set(error.kind === 'cancelled' ? 'cancelled' : 'failed');
    this.settle();
  }

  /**
   * Large channel messages are fetched asynchronously by Tauri, so the command can resolve before its last
   * batches are delivered. The run only succeeds once the first page's rows the summary counts are here.
   */
  private completeWhenFirstPageArrived(): void {
    const started = this.pendingStart;
    if (started === undefined || this.statusState() !== 'running') {
      return;
    }
    const expected = Math.min(started.summary.rowsReturned, started.pageSize);
    if (this.rowsState().length < expected) {
      return;
    }
    this.bufferedState.set(started.loader.buffered);
    this.pageSizeState.set(started.pageSize);
    this.pageOffsetState.set(started.offset);
    this.rowsBufferedState.set(started.rowsBuffered);
    this.truncatedState.set(started.truncated);
    this.atMemoryLimitState.set(started.atMemoryLimit);
    this.fetcherState.set(started.fetchMore);
    this.sorterState.set(started.sorter);
    this.hasMoreState.set(started.hasMore);
    this.stableOrderState.set(started.stableOrder);
    this.keyColumnsState.set(started.keyColumns);
    this.editableState.set(started.editable);
    this.editTargetState.set(started.editTarget);
    this.columnSourcesState.set(started.columnSources);
    this.resultIdState.set(started.resultId);
    this.changedSchemaState.set(started.changesSchema);
    this.summaryState.set(started.summary);
    this.statusState.set('succeeded');
    this.settle();
  }

  private async loadAt(offset: number, pageSize: number, totalRows?: number): Promise<void> {
    const loader = this.loader;
    if (loader === undefined || this.disposed) {
      return;
    }
    const request = ++this.pageRequest;
    this.loadingPageState.set(true);
    this.pageErrorState.set(undefined);
    try {
      const page = await loader.load(offset, pageSize, totalRows);
      if (request !== this.pageRequest) {
        return;
      }
      this.rowsState.set(page.rows);
      this.pageOffsetState.set(page.offset);
      this.pageSizeState.set(pageSize);
      this.hasMoreState.set(page.hasMore);
    } catch (rejection) {
      if (request === this.pageRequest) {
        this.pageErrorState.set(toIpcError(rejection));
      }
    } finally {
      if (request === this.pageRequest) {
        this.loadingPageState.set(false);
      }
    }
  }
}
