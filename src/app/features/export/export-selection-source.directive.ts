import { DestroyRef, Directive, effect, inject, input } from '@angular/core';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { ExportSelectionsService } from './export-selections.service';
import { ResultsGridComponent } from '@results/grid/results-grid.component';

/**
 * Publishes a grid's selection for the run it shows, so the Export menu can export it:
 * `<app-results-grid [oxExportSelection]="run" ... />`. Use it only inside the grid's `@defer` block, so the
 * grid stays in its lazy chunk.
 */
@Directive({ selector: 'app-results-grid[oxExportSelection]' })
export class ExportSelectionSourceDirective {
  readonly oxExportSelection = input.required<QueryRun>();

  constructor() {
    const grid = inject(ResultsGridComponent);
    const selections = inject(ExportSelectionsService);
    let registered: QueryRun | null = null;
    // Registering with the external registry is a side effect; it follows the run input.
    effect(() => {
      const run = this.oxExportSelection();
      if (registered !== null && registered !== run) {
        selections.unregister(registered, grid.selectedRange);
      }
      selections.register(run, grid.selectedRange);
      registered = run;
    });
    inject(DestroyRef).onDestroy(() => {
      if (registered !== null) {
        selections.unregister(registered, grid.selectedRange);
      }
    });
  }
}
