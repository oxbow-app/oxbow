import { Component, computed, input } from '@angular/core';
import { LucideArrowUpRight } from '@lucide/angular';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { formatCell } from '@results/cells/format/format-cell';
import { GridValue } from '@shared/cells/grid-value';
import { RowEdits } from '@row-edits/models/edit-state';
import { ColumnLabelComponent } from '@results/grid/column-label/column-label.component';
import { ColumnSpan } from '@results/grid/selection/models/column-span';
import { GridRowState } from '@results/grid/models/grid-view-row';

/**
 * One grid row. Presentational and cheap to skip: every input is a primitive or a reference that only changes
 * when this row changes, so moving the selection re-renders only the rows it touches. Pointer and keyboard
 * events are handled by the grid, which finds rows and cells by their `data-row` / `data-col` attributes.
 *
 * In the normal grid a row is a record: its header is the row number and `state` marks the whole row. In the
 * transposed grid a row is a column of the result (`field`): its header is the column's label and
 * `cellStates` marks each record's cell.
 */
@Component({
  selector: 'tr[appResultsRow]',
  imports: [ColumnLabelComponent, LucideArrowUpRight],
  templateUrl: './results-grid-row.component.html',
  styleUrl: './results-grid-row.component.css',
  host: {
    '[attr.data-row]': 'rowIndex()',
    '[attr.aria-rowindex]': 'rowIndex() + 2',
    '[attr.aria-selected]': 'headerSelected()',
    '[class.deleted]': "state() === 'deleted'",
    '[class.inserted]': "state() === 'inserted'",
  },
})
export class ResultsGridRowComponent {
  /** The row's values in column order: the page's cells, or an inserted row's values. */
  readonly values = input.required<readonly GridValue[]>();
  /** Edited cells of this row, if any. */
  readonly edits = input<RowEdits | undefined>(undefined);
  readonly rowIndex = input.required<number>();
  /** What the row-number column shows: the 1-based row number, or `+` for an inserted row. */
  readonly label = input('');
  readonly state = input<GridRowState>('clean');
  /** Transposed grid: the result column this row shows, labelled in the header cell instead of `label`. */
  readonly field = input<ColumnMeta | undefined>(undefined);
  /** Transposed grid: each cell's record state (deleted, inserted), shared by every row. */
  readonly cellStates = input<readonly GridRowState[] | undefined>(undefined);
  /** Selected columns of this row, or `null`. */
  readonly span = input<ColumnSpan | null>(null);
  /** Column of the active cell when it is in this row, otherwise -1. */
  readonly activeCol = input(-1);
  /** Whether the whole row is selected, which highlights its header. */
  readonly headerSelected = input(false);
  /** Normal grid: per column, whether it is hidden (its cell stays, undisplayed, so indexes hold). */
  readonly hiddenColumns = input<readonly boolean[]>([]);
  /** Normal grid: per column, its sticky start when pinned, or `null`; shared by every row. */
  readonly pinStarts = input<readonly (string | null)[]>([]);
  /** Normal grid: the last pinned column, which draws the edge; -1 for none. */
  readonly lastPinned = input(-1);
  /**
   * Normal grid: per column, whether it holds a foreign key, which puts a peek button in its non-NULL cells
   * (the grid handles its clicks); shared by every row.
   */
  readonly linkColumns = input<readonly boolean[]>([]);

  private readonly displays = computed(() => {
    const edits = this.edits();
    return this.values().map((value, col) => formatCell(edits?.has(col) ? edits.get(col) : value));
  });
  private readonly edited = computed(() => {
    const edits = this.edits();
    return this.values().map((_, col) => edits?.has(col) ?? false);
  });
}
