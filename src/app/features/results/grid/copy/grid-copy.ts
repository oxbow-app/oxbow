import { toCsv } from '@results/cells/delimited/to-csv';
import { toTsv } from '@results/cells/delimited/to-tsv';
import { withHeaders } from '@results/cells/delimited/with-headers';
import { GridCopySources } from '@results/grid/copy/models/grid-copy-sources';
import { insertChanges } from '@results/grid/editing/insert-changes';
import { rangeValues } from '@results/grid/selection/range-values';
import { transposeMatrix } from '@results/grid/transpose/transpose-matrix';

/** Copies the grid's selection: as TSV or CSV laid out the way it is shown, or as `INSERT` statements. */
export class GridCopy {
  constructor(private readonly sources: GridCopySources) {}

  /** The selection as TSV or CSV, laid out the way it is shown, with the column names when asked. */
  selectionText(format: 'tsv' | 'csv', headers: boolean): string | null {
    const range = this.sources.range();
    if (range === null) {
      return null;
    }
    const values = rangeValues(this.sources.buffer, range);
    const transposed = this.sources.transposed();
    const laidOut = transposed ? transposeMatrix(values) : values;
    const rows = headers
      ? withHeaders(laidOut, this.selectedNames(range.left, range.right), transposed)
      : laidOut;
    return format === 'csv' ? toCsv(rows) : toTsv(rows);
  }

  /** Copies the selection as TSV or CSV. */
  copySelection(format: 'tsv' | 'csv', headers: boolean): void {
    this.copyText(this.selectionText(format, headers));
  }

  /**
   * Copies the selected rows as `INSERT` statements for the grid's table, one per row with the selected columns
   * and the values as shown. The backend writes them, with the literals of the engine.
   */
  async copyAsInsert(): Promise<void> {
    const range = this.sources.range();
    const source = this.sources.sqlPreview();
    if (range === null || source === null) {
      return;
    }
    const columns = this.selectedNames(range.left, range.right);
    const previews = await source
      .preview(insertChanges(rangeValues(this.sources.buffer, range), columns))
      .catch(() => []);
    this.copyText(
      previews.length === 0 ? null : previews.map(({ rendered }) => `${rendered};`).join('\n'),
    );
  }

  /** Copies a text; a failed write is dropped, as the user can simply copy again. */
  copyText(text: string | null): void {
    if (text !== null) {
      this.sources.clipboard(text).catch(() => undefined);
    }
  }

  private selectedNames(left: number, right: number): string[] {
    return this.sources
      .columns()
      .slice(left, right + 1)
      .map((column) => column.name);
  }
}
