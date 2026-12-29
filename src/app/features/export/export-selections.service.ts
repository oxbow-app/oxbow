import { Service, Signal, signal } from '@angular/core';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { CellRange } from '@results/grid/selection/models/cell-range';

/**
 * The grid selection of each shown run, so an Export menu outside the grid can export it. Grids register
 * through `ExportSelectionSource`; the menu reads `of(run)`.
 */
@Service()
export class ExportSelectionsService {
  private readonly ranges = signal<ReadonlyMap<QueryRun, Signal<CellRange | null>>>(new Map());

  /** The run's selected range (page coordinates), or null when no grid shows it. */
  of(run: QueryRun): CellRange | null {
    return this.ranges().get(run)?.() ?? null;
  }

  register(run: QueryRun, range: Signal<CellRange | null>): void {
    this.ranges.update((ranges) => new Map(ranges).set(run, range));
  }

  /** Forgets the run, unless another grid registered it since. */
  unregister(run: QueryRun, range: Signal<CellRange | null>): void {
    if (this.ranges().get(run) !== range) {
      return;
    }
    this.ranges.update((ranges) => {
      const next = new Map(ranges);
      next.delete(run);
      return next;
    });
  }
}
