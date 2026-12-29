import {
  Component,
  DestroyRef,
  afterNextRender,
  afterRenderEffect,
  computed,
  inject,
  input,
  linkedSignal,
  signal,
  viewChild,
} from '@angular/core';
import { NgTemplateOutlet } from '@angular/common';
import { PendingChange } from '@row-edits/ipc/pending-change';
import { LucideBot, LucideLoaderCircle, LucideX } from '@lucide/angular';
import { ExportSelectionSourceDirective } from '@export/export-selection-source.directive';
import { ResultsGridComponent } from '@results/grid/results-grid.component';
import type { ResultsGridComponent as LoadedGrid } from '@results/grid/results-grid.component';
import { ButtonComponent } from '@shared/button/button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { TableTab as TableTabModel } from '@tabs/models/workspace-tab';
import { TableStructureComponent } from '@structure/table-structure/table-structure.component';
import { TableViewsService } from '@structure/table-views.service';
import { SqlPreviewSource } from '@row-edits/models/sql-preview-source';
import { SessionStateService } from '@session/session-state.service';
import { TableView } from '@core/ipc/sessions/browse/table-view';
import { TableSession } from '@table-tabs/table-session';
import { TableSessionsService } from '@table-tabs/table-sessions.service';
import { queuedNoticeText } from '@table-tabs/queued-notice-text';
import { reviewNoticeText } from '@table-tabs/review-notice-text';
import { ReferencedRowsService } from '@table-tabs/references/referenced-rows.service';
import { tableReferencesResource } from '@table-tabs/references/table-references-resource';
import { RowReferences } from '@results/grid/references/models/row-references';
import { referenceLinks } from '@results/grid/references/reference-links';

/**
 * A table tab: one page of the table in the grid, editable when the table has a primary key. Saving applies
 * the edits in one transaction and reloads the page; a failed save keeps the edits and shows why.
 */
@Component({
  selector: 'app-table-tab',
  imports: [
    NgTemplateOutlet,
    ResultsGridComponent,
    TableStructureComponent,
    ExportSelectionSourceDirective,
    ErrorMessageComponent,
    ButtonComponent,
    IconButtonComponent,
    LucideBot,
    LucideLoaderCircle,
    LucideX,
  ],
  templateUrl: './table-tab.component.html',
  styleUrl: './table-tab.component.css',
  host: { '[class.showing-structure]': 'showingStructure()' },
})
export class TableTabComponent {
  private readonly sessions = inject(TableSessionsService);
  private readonly views = inject(TableViewsService);
  private readonly sessionState = inject(SessionStateService);
  private readonly referencedRows = inject(ReferencedRowsService);

  readonly tab = input.required<TableTabModel>();

  /** The foreign keys around the table, read from its structure. */
  private readonly tableReferences = tableReferencesResource(this.tab);

  private readonly showingStructure = computed(
    () => this.views.view(this.tab().id) === 'structure',
  );
  /** Once shown, the Structure view stays alive (hidden) so switching back and forth keeps its scroll. */
  private readonly structureOpened = linkedSignal<boolean, boolean>({
    source: this.showingStructure,
    computation: (showing, previous) => showing || (previous?.value ?? false),
  });

  private readonly session = computed(() => this.sessions.get(this.tab().id));
  /** The foreign keys placed on the grid's columns, for its foreign key menus and peek. */
  private readonly references = computed<RowReferences | null>(() => {
    const tables = this.tableReferences();
    const columns = this.session()?.shown()?.run.columns();
    if (tables === null || columns === undefined) {
      return null;
    }
    const sources = columns.map((column) => ({
      schema: tables.schema,
      table: tables.table,
      column: column.name,
    }));
    return {
      ...referenceLinks(sources, [tables]),
      loadRow: (request) => this.referencedRows.peek(request),
    };
  });
  /** The table's engine, which decides how the grid reads some type names (MySQL's `bit`). */
  private readonly engine = computed(() => this.sessionState.connection()?.engine ?? null);
  /** View SQL and Preview SQL in the grid: the statements saving would run on this table. */
  private readonly sqlPreview = computed<SqlPreviewSource | null>(() => {
    const session = this.session();
    if (session === undefined) {
      return null;
    }
    return {
      engine: this.sessionState.connection()?.engine ?? 'postgres',
      preview: (changes) => session.previewEdits(changes),
    };
  });
  private readonly loadError = computed(() => {
    const error = this.session()?.run()?.error();
    return error === undefined ? null : describeIpcError(error);
  });
  /**
   * The newest run's failure or cancellation while the grid still shows the rows before it: the grid stays
   * and the problem shows above it. Without a grid to keep, the problem takes its place.
   */
  private readonly problemOverGrid = computed<'failed' | 'cancelled' | null>(() => {
    const session = this.session();
    const status = session?.run()?.status();
    if (session?.shown() == null || (status !== 'failed' && status !== 'cancelled')) {
      return null;
    }
    return status;
  });

  /** By template name, so the grid stays in its lazy `@defer` chunk. */
  private readonly grid = viewChild<LoadedGrid>('grid');
  /**
   * The grid once it has rendered. The query finds it as soon as `@defer` creates it, before its inputs are
   * set, and reading its buffer then throws NG0950.
   */
  private readonly renderedGrid = signal<LoadedGrid | undefined>(undefined);
  /** Held apart from `session()`, which no longer finds the session once the tab is closed. */
  private attached: TableSession | undefined;
  /** The view whose rows the grid last showed, to tell a new sort or filter from a refresh. */
  private scrolledView: TableView | undefined;

  /** The banner over the grid while an agent's proposal is shown as pending edits. */
  private readonly reviewNotice = computed(() => {
    const review = this.session()?.review();
    return review == null ? null : reviewNoticeText(review);
  });
  /** Whether the review banner offers Dismiss: before its edits are in the grid, or when none matched. */
  private readonly reviewDismissable = computed(() => {
    const review = this.session()?.review();
    return review != null && (!review.loaded || review.missing >= review.proposal.changes.length);
  });
  /** The notice about the next waiting proposal, and whether Review can start it now. */
  private readonly queuedNotice = computed(() => {
    const session = this.session();
    const [next] = session?.queuedProposals() ?? [];
    if (session === undefined || next === undefined) {
      return null;
    }
    const state = { locked: session.locked(), reviewing: session.review() !== null };
    return {
      id: next.id,
      text: queuedNoticeText(next, session.queuedProposals().length, state),
      canReview: !state.locked && !state.reviewing,
    };
  });

  constructor() {
    afterRenderEffect(() => this.renderedGrid.set(this.grid()));
    afterRenderEffect(() => this.syncReview());
    afterRenderEffect(() => this.scrollToTopOnNewView());
    afterNextRender(() => {
      this.attached = this.session();
      this.attached?.bindLocked(computed(() => this.renderedGrid()?.buffer.hasChanges() ?? false));
      this.attached?.open();
    });
    inject(DestroyRef).onDestroy(() => this.attached?.dispose());
  }

  /** A new sort or filter starts at the first row; a refresh of the same view keeps the scroll. */
  private scrollToTopOnNewView(): void {
    const view = this.session()?.shownView() ?? null;
    const grid = this.renderedGrid();
    const scrolled = this.scrolledView;
    if (view === null || grid === undefined) {
      return;
    }
    this.scrolledView = view;
    if (scrolled !== undefined && scrolled !== view) {
      grid.scrollToTop();
    }
  }

  /** Once the edits are in the database the grid drops them, even if reloading the page failed. */
  private async save(session: TableSession, changes: PendingChange[]): Promise<void> {
    if (await session.save(changes)) {
      this.renderedGrid()?.discardChanges();
    }
  }

  /**
   * Puts the reviewed proposal into the grid's pending edits once its (filtered) page is in, and ends the review
   * when those edits are gone: saved through the grid's Save, or discarded.
   */
  private syncReview(): void {
    const session = this.session();
    const grid = this.renderedGrid();
    const run = session?.run();
    const review = session?.review();
    if (session === undefined || grid === undefined || run == null || review == null) {
      return;
    }
    if (review.loaded) {
      const shown = review.missing < review.proposal.changes.length;
      if (shown && !grid.buffer.hasChanges()) {
        session.endReview();
      }
      return;
    }
    // The buffer empties when the page's rows change, so wait for the last batch to reach the grid.
    if (run.status() !== 'succeeded' || grid.rows() !== run.rows()) {
      return;
    }
    session.markReviewLoaded(grid.buffer.load(review.proposal.changes));
  }
}
