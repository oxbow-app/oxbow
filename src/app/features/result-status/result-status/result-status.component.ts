import { Component, computed, inject } from '@angular/core';
import { PageControlsComponent } from '@results/pages/page-controls.component';
import { TableRowCountComponent } from '@table-tabs/table-row-count/table-row-count.component';
import { formatElapsed } from '@results/format/format-elapsed';
import { formatRows } from '@results/format/format-rows';
import { outcomeLabel } from '@query-tabs/outcome-label';
import { ActiveResultService } from '@result-status/active-result.service';

/**
 * The left side of the status bar for the active result: its rows (or rows affected; for a table tab, its
 * row count with Count Rows), its columns, the page controls when it has rows (numbered pages for
 * a table tab), and how long it took. Empty while no result is shown.
 */
@Component({
  selector: 'app-result-status',
  imports: [PageControlsComponent, TableRowCountComponent],
  templateUrl: './result-status.component.html',
  styleUrl: './result-status.component.css',
})
export class ResultStatusComponent {
  private readonly active = inject(ActiveResultService).state;

  /** "1,234 rows" for an editor result (all buffered rows), the page's rows for a table, or "3 rows affected". */
  private readonly rows = computed(() => {
    const run = this.active()?.run;
    const summary = run?.summary();
    if (run === undefined || summary === undefined) {
      return null;
    }
    if (run.columns().length === 0) {
      return outcomeLabel(run.columns(), summary);
    }
    return formatRows(run.rowsBuffered() ?? run.rows().length);
  });
  private readonly columns = computed(() => {
    const count = this.active()?.run.columns().length ?? 0;
    return count === 0 ? null : `${count} ${count === 1 ? 'column' : 'columns'}`;
  });
  private readonly elapsed = computed(() => {
    const summary = this.active()?.run.summary();
    return summary === undefined ? null : formatElapsed(summary.elapsedMs);
  });
  private readonly paged = computed(() => {
    const run = this.active()?.run;
    return run !== undefined && run.status() === 'succeeded' && run.columns().length > 0;
  });
  private readonly running = computed(() => this.active()?.run.status() === 'running');
  /** A table tab's exact row count, which gives its pager the page count. */
  private readonly totalRows = computed(() => this.active()?.rowCount?.rows() ?? null);
}
