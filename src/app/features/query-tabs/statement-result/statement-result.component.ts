import {
  afterNextRender,
  Component,
  computed,
  DestroyRef,
  inject,
  input,
  viewChild,
} from '@angular/core';
import { LucideCircleCheck, LucideCircleSlash, LucideLoaderCircle, LucideX } from '@lucide/angular';
import { PendingChange } from '@row-edits/ipc/pending-change';
import type { ResultsGridComponent as LoadedGrid } from '@results/grid/results-grid.component';
import { NO_UNSAVED_EDITS } from '@query-tabs/models/no-unsaved-edits';
import { SqlPreviewSource } from '@row-edits/models/sql-preview-source';
import { SessionStateService } from '@session/session-state.service';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { QuerySession } from '@query-tabs/query-session';
import { ExportSelectionSourceDirective } from '@export/export-selection-source.directive';
import { ResultsGridComponent } from '@results/grid/results-grid.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { formatElapsed } from '@results/format/format-elapsed';
import { StatementResult } from '@query-tabs/models/statement-result';
import { outcomeLabel } from '@query-tabs/outcome-label';
import { resultReferencesResource } from '@query-tabs/references/result-references-resource';
import { ReferencedRowsService } from '@table-tabs/references/referenced-rows.service';

/**
 * One result tab of a query tab: the rows in the grid (loaded with `@defer`), "3 rows affected" for a
 * statement without rows, or why the statement failed. A result of one table, with its primary key, can be
 * edited in the grid like a table tab; saving runs the statement again.
 *
 * The headers sort the rows like a table tab's, but in memory over the loaded rows (`QueryRun.sortBy`)
 * instead of with a new query. Sorting waits until the rows stop arriving.
 */
@Component({
  selector: 'app-statement-result',
  imports: [
    ResultsGridComponent,
    ExportSelectionSourceDirective,
    ErrorMessageComponent,
    LucideCircleCheck,
    LucideCircleSlash,
    LucideLoaderCircle,
    LucideX,
    IconButtonComponent,
  ],
  templateUrl: './statement-result.component.html',
  styleUrl: './statement-result.component.css',
})
export class StatementResultViewComponent {
  readonly result = input.required<StatementResult>();
  /** The query tab's session, which saves the grid's edits. */
  readonly session = input.required<QuerySession>();

  private readonly sessionState = inject(SessionStateService);
  private readonly referencedRows = inject(ReferencedRowsService);
  private readonly grid = viewChild<LoadedGrid>('grid');
  private readonly engine = computed(() => this.sessionState.connection()?.engine ?? null);
  /** View SQL and Preview SQL in the grid: the statements saving would run on the result's table. */
  private readonly sqlPreview = computed<SqlPreviewSource | null>(() => {
    const result = this.result();
    if (result.run.editTarget() === null) {
      return null;
    }
    const session = this.session();
    return {
      engine: this.sessionState.connection()?.engine ?? 'postgres',
      preview: (changes) => session.previewEdits(result, changes),
    };
  });

  private readonly run = computed(() => this.result().run);
  /** The foreign keys around the rows, by the tables their columns read, for the grid's menus and peek. */
  private readonly references = resultReferencesResource(this.run);
  /** Rows show as soon as the columns arrive, while the rest of the first page streams in. */
  private readonly hasGrid = computed(() => {
    const run = this.run();
    return run.columns().length > 0 && (run.status() === 'running' || run.status() === 'succeeded');
  });
  /** Why the headers cannot sort now, as their tooltip; null once the loaded rows can be sorted. */
  private readonly sortBlocked = computed(() => {
    const run = this.run();
    if (run.status() === 'running' || run.fetchingMore()) {
      return 'Sorting is available once the rows have loaded';
    }
    if (run.sorting()) {
      return 'Sorting…';
    }
    return run.sortable() ? null : 'These rows cannot be sorted';
  });
  private readonly outcome = computed(() => {
    const run = this.run();
    const summary = run.summary();
    return summary === undefined ? '' : outcomeLabel(run.columns(), summary);
  });
  private readonly elapsed = computed(() => {
    const summary = this.run().summary();
    return summary === undefined ? '' : formatElapsed(summary.elapsedMs);
  });
  private readonly error = computed(() => {
    const error = this.run().error();
    return error === undefined ? null : describeIpcError(error);
  });

  constructor() {
    // The session asks before a new run or a close would drop the grid's unsaved edits.
    afterNextRender(() =>
      this.result().unsavedEdits.set(computed(() => this.grid()?.buffer.hasChanges() ?? false)),
    );
    inject(DestroyRef).onDestroy(() => this.result().unsavedEdits.set(NO_UNSAVED_EDITS));
  }

  private async save(changes: PendingChange[]): Promise<void> {
    if (await this.session().saveEdits(this.result(), changes)) {
      this.grid()?.discardChanges();
    }
  }
}
