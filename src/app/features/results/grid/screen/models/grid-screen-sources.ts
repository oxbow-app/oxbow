import { ElementRef, Signal } from '@angular/core';
import { CellPosition } from '@results/grid/selection/models/cell-position';

/** The elements and state the grid's screen positions come from. */
export type GridScreenSources = {
  table: Signal<ElementRef<HTMLTableElement>>;
  scroller: Signal<ElementRef<HTMLElement>>;
  /** The grid's own element, to tell whether focus is inside it. */
  host: HTMLElement;
  document: Document;
  /** Whether records are shown as columns, which swaps the screen's rows and columns. */
  transposed: Signal<boolean>;
  /** The active cell, in records and columns of the result. */
  active: Signal<CellPosition | null>;
};
