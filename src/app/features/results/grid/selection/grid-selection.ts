import { Signal, computed, signal } from '@angular/core';
import { CellPosition } from '@results/grid/selection/models/cell-position';
import { CellRange } from '@results/grid/selection/models/cell-range';
import { ColumnSpan } from '@results/grid/selection/models/column-span';
import { GridSize } from '@results/grid/selection/models/grid-size';
import { SelectionMode } from '@results/grid/selection/models/selection-mode';

const ORIGIN: CellPosition = { row: 0, col: 0 };

/**
 * The grid's selection as signals: an active cell (the one with focus) and an anchor. The selected range spans
 * from the anchor to the active cell; `rows` mode widens it to whole rows, `columns` mode to whole columns and
 * `all` mode to every cell.
 * Positions are clamped to the grid's size, so a shorter page never leaves the selection outside it.
 */
export class GridSelection {
  private readonly activeState = signal<CellPosition>(ORIGIN);
  private readonly anchorState = signal<CellPosition>(ORIGIN);
  private readonly modeState = signal<SelectionMode>('cells');

  readonly mode = this.modeState.asReadonly();
  /** The focused cell, or `null` when the grid has no cells. */
  readonly active = computed(() => this.clamp(this.activeState()));
  readonly anchor = computed(() => this.clamp(this.anchorState()));
  /** The selected rectangle, or `null` when the grid has no cells. */
  readonly range = computed<CellRange | null>(() => {
    const active = this.active();
    const anchor = this.anchor();
    if (active === null || anchor === null) {
      return null;
    }
    const { rows, cols } = this.size();
    const mode = this.modeState();
    return {
      top: mode === 'columns' || mode === 'all' ? 0 : Math.min(active.row, anchor.row),
      bottom: mode === 'columns' || mode === 'all' ? rows - 1 : Math.max(active.row, anchor.row),
      left: mode === 'rows' || mode === 'all' ? 0 : Math.min(active.col, anchor.col),
      right: mode === 'rows' || mode === 'all' ? cols - 1 : Math.max(active.col, anchor.col),
    };
  });
  /** Whether more than the active cell is selected. */
  readonly isMultiple = computed(() => {
    const range = this.range();
    return range !== null && (range.top !== range.bottom || range.left !== range.right);
  });

  /**
   * The selected columns and rows as spans, kept while they do not change: extending the selection down keeps
   * the column span, so the rows already selected keep their input and do not render again.
   */
  private readonly selectedColumns = computed<ColumnSpan | null>(
    () => {
      const range = this.range();
      return range === null ? null : { from: range.left, to: range.right };
    },
    { equal: sameSpan },
  );
  private readonly selectedRows = computed<ColumnSpan | null>(
    () => {
      const range = this.range();
      return range === null ? null : { from: range.top, to: range.bottom };
    },
    { equal: sameSpan },
  );

  /** Selected columns per row; rows in the range share one span object and the others stay `null`. */
  readonly rowSpans = computed<(ColumnSpan | null)[]>(() => {
    const range = this.range();
    const span = this.selectedColumns();
    return Array.from({ length: this.size().rows }, (_, row) =>
      range !== null && row >= range.top && row <= range.bottom ? span : null,
    );
  });
  /**
   * Selected rows per column, for the transposed grid (where a column is shown as a row); columns in the range
   * share one span object and the others stay `null`.
   */
  readonly columnSpans = computed<(ColumnSpan | null)[]>(() => {
    const range = this.range();
    const span = this.selectedRows();
    return Array.from({ length: this.size().cols }, (_, col) =>
      range !== null && col >= range.left && col <= range.right ? span : null,
    );
  });
  /** Per row, whether it is selected as a whole (row or select-all mode). */
  readonly wholeRows = computed(() => {
    const range = this.range();
    const whole = this.modeState() === 'rows' || this.modeState() === 'all';
    return Array.from(
      { length: this.size().rows },
      (_, row) => whole && range !== null && row >= range.top && row <= range.bottom,
    );
  });
  /** Per column, whether it is selected as a whole (column or select-all mode). */
  readonly wholeColumns = computed(() => {
    const range = this.range();
    const whole = this.modeState() === 'columns' || this.modeState() === 'all';
    return Array.from(
      { length: this.size().cols },
      (_, col) => whole && range !== null && col >= range.left && col <= range.right,
    );
  });

  constructor(private readonly size: Signal<GridSize>) {}

  /** Makes this cell active; with `extend` the anchor stays and the range grows to it. */
  moveTo(position: CellPosition, extend = false): void {
    const target = this.clamp(position);
    if (target === null) {
      return;
    }
    this.activeState.set(target);
    if (!extend) {
      this.anchorState.set(target);
      this.modeState.set('cells');
    }
  }

  /** Moves the active cell by a number of rows and columns, stopping at the edges. */
  moveBy(rows: number, cols: number, extend = false): void {
    const active = this.active();
    if (active === null) {
      return;
    }
    this.moveTo({ row: active.row + rows, col: active.col + cols }, extend);
  }

  /** Selects whole rows: this one, or from the anchor's row to this one with `extend`. */
  selectRow(row: number, extend = false): void {
    const col = this.active()?.col ?? 0;
    this.moveTo({ row, col }, extend);
    this.modeState.set('rows');
  }

  /** Selects whole columns: this one, or from the anchor's column to this one with `extend`. */
  selectColumn(col: number, extend = false): void {
    const row = this.active()?.row ?? 0;
    this.moveTo({ row, col }, extend);
    this.modeState.set('columns');
  }

  /** Selects every cell, keeping the active cell where it is. */
  selectAll(): void {
    this.modeState.set('all');
  }

  /** Shrinks the selection to the active cell. */
  collapse(): void {
    const active = this.active();
    if (active !== null) {
      this.moveTo(active);
    }
  }

  private clamp(position: CellPosition): CellPosition | null {
    const { rows, cols } = this.size();
    if (rows === 0 || cols === 0) {
      return null;
    }
    return {
      row: Math.min(rows - 1, Math.max(0, position.row)),
      col: Math.min(cols - 1, Math.max(0, position.col)),
    };
  }
}

function sameSpan(a: ColumnSpan | null, b: ColumnSpan | null): boolean {
  return a === b || (a !== null && b !== null && a.from === b.from && a.to === b.to);
}
