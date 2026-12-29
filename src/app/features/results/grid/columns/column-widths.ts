import { linkedSignal } from '@angular/core';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { defaultColumnWidth } from '@results/grid/columns/default-column-width';
import { ColumnWidthSources } from '@results/grid/columns/models/column-width-sources';
import { sameColumns } from '@results/grid/same-columns';

/**
 * The width of each column of the result, hidden ones included. Kept while the same columns come back (a new
 * sort or filter), so the widths the user dragged stay; new columns or another text size start from the defaults.
 */
export class ColumnWidths {
  readonly widths = linkedSignal<{ columns: readonly ColumnMeta[]; fontSize: number }, number[]>({
    source: () => ({ columns: this.sources.columns(), fontSize: this.sources.fontSize() }),
    computation: ({ columns, fontSize }, previous) => {
      if (
        previous !== undefined &&
        previous.source.fontSize === fontSize &&
        sameColumns(previous.source.columns, columns)
      ) {
        return previous.value;
      }
      return columns.map((column) => defaultColumnWidth(column, fontSize));
    },
  });

  constructor(private readonly sources: ColumnWidthSources) {}

  resize(col: number, width: number): void {
    this.widths.update((widths) => widths.map((current, i) => (i === col ? width : current)));
  }
}
