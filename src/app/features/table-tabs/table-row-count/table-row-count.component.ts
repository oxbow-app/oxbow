import { Component, computed, input } from '@angular/core';
import { LucideLoaderCircle } from '@lucide/angular';
import { formatRows } from '@results/format/format-rows';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { TableRowCounter } from '@table-tabs/table-row-counter';

/** The part of a `TableRowCounter` the status bar reads and drives. */
export type RowCountView = Pick<
  TableRowCounter,
  'state' | 'counting' | 'rows' | 'count' | 'cancel'
>;

/**
 * The status bar's row total for a table tab: "12,345 rows" once counted, and Count Rows, which counts them
 * exactly. While it counts, Stop (or ⌘.) cancels it; the pages stay usable meanwhile.
 */
@Component({
  selector: 'app-table-row-count',
  imports: [LucideLoaderCircle],
  templateUrl: './table-row-count.component.html',
  styleUrl: './table-row-count.component.css',
})
export class TableRowCountComponent {
  readonly counter = input.required<RowCountView>();

  private readonly label = computed(() => {
    const counter = this.counter();
    const rows = counter.rows();
    if (rows !== null) {
      return formatRows(rows);
    }
    return counter.counting() ? 'Counting rows…' : null;
  });
  private readonly failure = computed(() => {
    const state = this.counter().state();
    return state.status === 'failed' ? describeIpcError(state.error).title : null;
  });
  private readonly countLabel = computed(() =>
    this.counter().rows() === null ? 'Count Rows' : 'Count Again',
  );

  private count(): void {
    void this.counter().count();
  }

  private stop(): void {
    void this.counter().cancel();
  }
}
