import { ColumnLayout, NO_COLUMN_LAYOUT } from '@results/grid/columns/models/column-layout';
import { Signal, computed, linkedSignal, signal } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { ChangeProposal } from '@table-tabs/ipc/change-proposal';
import { EditPreview } from '@row-edits/ipc/edit-preview';
import { EMPTY_TABLE_VIEW } from '@core/ipc/sessions/browse/empty-table-view';
import { MAX_PAGE_SIZE } from '@core/ipc/sessions/browse/max-page-size';
import { PendingChange } from '@row-edits/ipc/pending-change';
import { SortKey } from '@core/ipc/common/sort-key';
import { TableRef } from '@core/ipc/common/table-ref';
import { TableView } from '@core/ipc/sessions/browse/table-view';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { ErrorDescription } from '@shared/errors/error-description';
import { ProposalReview } from '@table-tabs/models/proposal-review';
import { ShownRun } from '@table-tabs/models/shown-run';
import { TableSessionContext } from '@table-tabs/models/table-session-context';
import { TableRowCounter } from '@table-tabs/table-row-counter';

const NOT_LOCKED: Signal<boolean> = signal(false).asReadonly();
const NOT_CONNECTED: IpcError = { kind: 'sessionNotFound', sessionId: '' };

/**
 * The state of one table tab: the browse run of the table (one page), its sort and filter, saving grid edits
 * and refreshing. Nothing loads until `open()`, which the tab's component calls when it first renders. The
 * view lives as long as the tab; it is not saved with the open tabs.
 */
export class TableSession {
  private readonly runState = signal<QueryRun | null>(null);
  private readonly savingState = signal(false);
  /** Why the last save failed; `applied` when the edits were saved and only reloading the page failed. */
  private readonly saveErrorState = signal<{ error: IpcError; applied: boolean } | null>(null);
  private readonly lockedSource = signal(NOT_LOCKED);
  private readonly viewState = signal<TableView>(EMPTY_TABLE_VIEW);

  /** The browse of the current page; replaced on refresh. */
  readonly run = this.runState.asReadonly();
  readonly saving = this.savingState.asReadonly();
  readonly saveError = computed<ErrorDescription | null>(() => {
    const failure = this.saveErrorState();
    if (failure === null) {
      return null;
    }
    const description = describeIpcError(failure.error);
    if (!failure.applied) {
      return description;
    }
    return {
      title:
        'The changes were saved, but the page couldn’t be reloaded. Refresh the table to see them.',
      detail: description.detail,
    };
  });
  /**
   * The run the grid shows. A new sort, filter or refresh replaces `run` at once, but the grid keeps showing
   * the run before it (its rows, its column widths, its scroll) until the new one succeeds, so the grid is not
   * rebuilt. Only the very first load shows its run while still streaming. A run that fails or is cancelled
   * never replaces it.
   */
  readonly shown = linkedSignal<
    { run: QueryRun | null; succeeded: boolean; hasColumns: boolean },
    ShownRun | null
  >({
    source: () => {
      const run = this.runState();
      return {
        run,
        succeeded: run?.status() === 'succeeded',
        hasColumns: (run?.columns().length ?? 0) > 0,
      };
    },
    computation: ({ run, succeeded, hasColumns }, previous) => {
      if (run === null) {
        return null;
      }
      const before = previous?.value ?? null;
      if (before?.run === run) {
        return before;
      }
      if (succeeded || (before === null && hasColumns)) {
        return { run, view: this.viewState() };
      }
      return before;
    },
  });
  /** A newer run is loading while the grid still shows the one before it. */
  readonly refreshing = computed(() => {
    const run = this.runState();
    const shown = this.shown();
    return run !== null && shown !== null && shown.run !== run && run.status() === 'running';
  });
  /**
   * The sort and filter of the shown rows, a new object each time either changes. The grid goes back to the
   * top when it changes; a refresh of the same view keeps the scroll.
   */
  readonly shownView = computed(() => this.shown()?.view ?? null);
  /** Whether the grid shows the table transposed (records as columns); kept while the tab is open. */
  readonly transposed = signal(false);
  /** The grid's hidden and pinned columns; kept while the tab is open. */
  readonly columnLayout = signal<ColumnLayout>(NO_COLUMN_LAYOUT);
  /** Whether the grid's column finder is open; the toolbar's Find Column button opens it. */
  readonly findingColumn = signal(false);
  /** The sort keys and `WHERE` condition every page is queried with. */
  readonly view = this.viewState.asReadonly();
  readonly sort = computed(() => this.viewState().sort);
  readonly filter = computed(() => this.viewState().filter);
  /** The grid holds unsaved edits, so the page must not change. */
  readonly locked = computed(() => this.lockedSource()());

  private readonly queueState = signal<readonly ChangeProposal[]>([]);
  private readonly reviewState = signal<ProposalReview | null>(null);
  /**
   * Agent proposals waiting for their turn: they arrived while the grid had the user's own unsaved edits, or
   * while another proposal was under review. They are never mixed into pending edits silently.
   */
  readonly queuedProposals = this.queueState.asReadonly();
  /** The proposal shown as the grid's pending edits, or about to be once its page loads. */
  readonly review = this.reviewState.asReadonly();
  /** The table's exact row count under the current filter, once the user asks for it. */
  readonly rowCount: TableRowCounter;

  constructor(
    readonly table: TableRef,
    private readonly context: TableSessionContext,
  ) {
    this.rowCount = new TableRowCounter(table, {
      ipc: context.rowsIpc,
      sessionId: () => context.sessionId(),
      view: this.view,
      newCountId: () => context.newCountId(),
    });
  }

  /** Starts browsing the first page; does nothing once a page is loaded. */
  open(): void {
    if (this.runState() !== null) {
      return;
    }
    this.browse(0, this.context.pageSize());
  }

  /** Queries the current page again, with the same page size. */
  refresh(): void {
    const run = this.runState();
    if (run === null || this.locked()) {
      return;
    }
    this.browse(run.pageOffset(), run.pageSize());
  }

  /** Sorts by `sort` (empty: primary key order) and loads the first page. Ignored while edits are pending. */
  sortBy(sort: SortKey[]): void {
    this.changeView({ ...this.viewState(), sort });
  }

  /**
   * Filters by an SQL condition (blank clears it) and loads the first page. Ignored while edits are pending.
   * A condition the backend rejects or the server cannot run fails the run, which shows the error.
   */
  filterBy(filter: string | null): void {
    const condition = filter?.trim() ?? '';
    this.changeView({ ...this.viewState(), filter: condition === '' ? null : condition });
  }

  /** Lets the grid's pending edits lock the page controls. */
  bindLocked(locked: Signal<boolean>): void {
    this.lockedSource.set(locked);
  }

  /**
   * Applies the grid's edits in one transaction and reloads the page on success. On failure the error is
   * shown and the grid keeps its edits, so the user can fix them and save again.
   *
   * Resolves to whether the edits were applied. The grid then drops them even when the reload fails: they are
   * in the database, and saving them again would repeat every insert.
   */
  async save(changes: PendingChange[]): Promise<boolean> {
    const sessionId = this.context.sessionId();
    const run = this.runState();
    if (sessionId === null || run === null || this.savingState() || changes.length === 0) {
      return false;
    }
    this.savingState.set(true);
    this.saveErrorState.set(null);
    try {
      await this.context.edits.applyEdits(sessionId, this.table, changes);
    } catch (failure) {
      this.saveErrorState.set({ error: toIpcError(failure), applied: false });
      this.savingState.set(false);
      return false;
    }
    if (changes.some((change) => change.kind !== 'update')) {
      this.rowCount.refresh();
    }
    await run.goToPage(run.pageIndex());
    const reloadError = run.pageError();
    if (reloadError !== undefined) {
      this.saveErrorState.set({ error: reloadError, applied: true });
    }
    this.savingState.set(false);
    return true;
  }

  /** The statements saving these changes would run, rendered for display; nothing reaches the database. */
  previewEdits(changes: PendingChange[]): Promise<EditPreview[]> {
    const sessionId = this.context.sessionId();
    if (sessionId === null) {
      return Promise.reject(NOT_CONNECTED);
    }
    return this.context.edits.previewEdits(sessionId, this.table, changes);
  }

  dismissSaveError(): void {
    this.saveErrorState.set(null);
  }

  /**
   * Takes an agent's proposal for this table. With no unsaved edits and no other review, its review starts
   * right away; otherwise it waits in `queuedProposals` until the user asks for it with `reviewNext`.
   */
  propose(proposal: ChangeProposal): void {
    this.queueState.update((queue) => [...queue, proposal]);
    this.reviewNext();
  }

  /**
   * Starts reviewing the first queued proposal: the page is filtered to the rows it touches and grows to hold
   * them all (the backend caps a proposal below the largest page), and the tab loads its changes into the grid
   * once that page is in. Does nothing while the grid has unsaved edits or another proposal is under review.
   */
  reviewNext(): void {
    const [next, ...rest] = this.queueState();
    if (next === undefined || this.locked() || this.reviewState() !== null) {
      return;
    }
    this.queueState.set(rest);
    this.reviewState.set({ proposal: next, loaded: false, missing: 0 });
    if (next.filter !== null) {
      const touched = next.changes.filter((change) => change.kind !== 'insert').length;
      const pageSize = Math.max(this.runState()?.pageSize() ?? this.context.pageSize(), touched);
      this.changeView(
        { ...this.viewState(), filter: next.filter },
        Math.min(MAX_PAGE_SIZE, pageSize),
      );
    }
  }

  /** The tab put the review's changes in the grid; `missing` of them had no row on the page. */
  markReviewLoaded(missing: number): void {
    this.reviewState.update((review) =>
      review === null ? null : { ...review, loaded: true, missing },
    );
  }

  /** The review is over: its edits were saved or discarded, or the user dismissed it. */
  endReview(): void {
    this.reviewState.set(null);
  }

  /** Drops a queued proposal without reviewing it. */
  dropProposal(id: string): void {
    this.queueState.update((queue) => queue.filter((proposal) => proposal.id !== id));
  }

  dispose(): void {
    void this.runState()?.dispose();
    void this.rowCount.cancel();
    this.runState.set(null);
  }

  /**
   * A new view starts over at the first page, keeping the page size unless another is given. A new filter
   * drops the row count: it counted other rows.
   */
  private changeView(view: TableView, pageSize = this.runState()?.pageSize()): void {
    if (this.locked()) {
      return;
    }
    if (view.filter !== this.viewState().filter) {
      this.rowCount.reset();
    }
    this.viewState.set(view);
    this.browse(0, pageSize);
  }

  private browse(offset: number, pageSize: number | undefined): void {
    const sessionId = this.context.sessionId();
    if (sessionId === null) {
      return;
    }
    const view = this.viewState();
    const run = this.context.ipc.browseTable(sessionId, this.table.schema ?? '', this.table.table, {
      offset,
      pageSize,
      view,
    });
    void this.runState()?.dispose();
    this.saveErrorState.set(null);
    this.runState.set(run);
    void run.finished.then(() => {
      const summary = run.summary();
      if (summary !== undefined) {
        this.context.updateTimeZone(summary.timeZone);
      }
      if (run.status() === 'succeeded' && view.filter !== null) {
        this.context.rememberFilter(view.filter);
      }
    });
  }
}
