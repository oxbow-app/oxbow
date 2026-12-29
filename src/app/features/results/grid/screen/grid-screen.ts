import { CellPosition } from '@results/grid/selection/models/cell-position';
import { swapAxes } from '@results/grid/transpose/swap-axes';
import { GridScreenSources } from '@results/grid/screen/models/grid-screen-sources';

/**
 * Where the grid's records and columns are on screen: the cell element of a position, the position under the
 * pointer or focus, and focusing or scrolling to the active cell. Positions are records and columns of the
 * result; the transposed grid shows them with the axes swapped.
 */
export class GridScreen {
  constructor(private readonly sources: GridScreenSources) {}

  cellElement(position: CellPosition): HTMLTableCellElement | undefined {
    const screen = this.swap(position);
    return this.body()?.rows[screen.row]?.cells[screen.col + 1];
  }

  /** The cell under the pointer or focus, as a record and column of the result. */
  positionOf(target: Element): CellPosition | null {
    const row = this.rowOf(target);
    const cell = target.closest('td[data-col]');
    if (row === null || cell === null) {
      return null;
    }
    return this.swap({ row, col: Number(cell.getAttribute('data-col')) });
  }

  /** The body row on screen under a target: a record, or a column of the result when transposed. */
  rowOf(target: Element): number | null {
    const row = target.closest('tbody tr[data-row]');
    return row === null ? null : Number(row.getAttribute('data-row'));
  }

  /** The column of a header under the pointer, as an index of the result; `null` for any other target. */
  headerColumnOf(target: Element): number | null {
    if (this.sources.transposed()) {
      return target.closest('th.row-header.field') === null ? null : this.rowOf(target);
    }
    const header = target.closest('thead th.column[data-col]');
    return header === null ? null : Number(header.getAttribute('data-col'));
  }

  /** Rows that fit in the scroller, for Page Up and Page Down. */
  visibleRows(): number {
    const scroller = this.sources.scroller().nativeElement;
    const rowHeight = this.body()?.rows[0]?.offsetHeight ?? 0;
    if (rowHeight === 0) {
      return 10;
    }
    return Math.max(1, Math.floor(scroller.clientHeight / rowHeight) - 1);
  }

  /** Focuses the active cell (it exists already, its tabindex follows on the next render) and scrolls to it. */
  focusActive(): void {
    const element = this.activeElement();
    if (element === undefined) {
      return;
    }
    element.focus({ preventScroll: true });
    element.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  }

  /**
   * After a toggle: scrolls the active cell, now on the other axis, into view. It takes focus when the grid
   * had it (the corner button) or nothing had; a toggle from the menu while typing SQL leaves the editor alone.
   */
  revealActive(): void {
    const element = this.activeElement();
    if (element === undefined) {
      return;
    }
    const focused = this.sources.document.activeElement;
    if (
      focused === null ||
      focused === this.sources.document.body ||
      this.sources.host.contains(focused)
    ) {
      element.focus({ preventScroll: true });
    }
    element.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  }

  /** Scrolls a found column into view: its header, or its row when transposed. */
  revealColumn(col: number): void {
    if (this.sources.transposed()) {
      this.body()?.rows[col]?.scrollIntoView?.({ block: 'center', inline: 'nearest' });
      return;
    }
    this.sources
      .table()
      .nativeElement.tHead?.querySelector(`th[data-col="${col}"]`)
      ?.scrollIntoView?.({ block: 'nearest', inline: 'center' });
  }

  private activeElement(): HTMLTableCellElement | undefined {
    const active = this.sources.active();
    return active === null ? undefined : this.cellElement(active);
  }

  private body(): HTMLTableSectionElement | undefined {
    return this.sources.table().nativeElement.tBodies[0];
  }

  /** Between a record and column of the result and a row and column on screen; the swap is its own inverse. */
  private swap(position: CellPosition): CellPosition {
    return this.sources.transposed() ? swapAxes(position) : position;
  }
}
