import { signal } from '@angular/core';
import { CellAnchor } from '@results/grid/cell-anchor';
import { GridValue } from '@shared/cells/grid-value';
import { linkRequest } from '@results/grid/references/link-request';
import { RowReferences, RowsRequest } from '@results/grid/references/models/row-references';

let nextPeekId = 0;

/**
 * The grid's peek at the row a foreign key cell points at: which row, and the CSS anchor name it hangs from,
 * moved to the cell it was opened on.
 */
export class GridPeek {
  /** The anchor the peek popover positions itself by. */
  private readonly cellAnchor = new CellAnchor(`--ox-cell-peek-${nextPeekId++}`);
  /** The anchor name the peek popover positions itself by. */
  readonly anchor = this.cellAnchor.name;

  private readonly requestState = signal<RowsRequest | null>(null);
  /** The row shown, or null while closed. */
  readonly request = this.requestState.asReadonly();

  /**
   * Opens the peek on a cell of column `col` in a row with these values, following the first foreign key the
   * column belongs to; `false` (and nothing opens) when it belongs to none or a key value is NULL.
   */
  open(
    references: RowReferences | null,
    values: readonly GridValue[],
    col: number,
    cell: HTMLElement,
  ): boolean {
    const link = references?.outgoing.find((outgoing) =>
      outgoing.key.some((column) => column.col === col),
    );
    const request = link === undefined ? null : linkRequest(link, values);
    if (request === null) {
      return false;
    }
    this.cellAnchor.moveTo(cell);
    this.requestState.set(request);
    return true;
  }

  close(): void {
    this.requestState.set(null);
    this.cellAnchor.moveTo(undefined);
  }
}
