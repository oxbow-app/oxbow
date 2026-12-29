import { Signal } from '@angular/core';
import { TransposedWidths } from '@results/grid/transpose/transposed-widths';

/** What the widths of the grid's `<col>` elements depend on. */
export type GridTrackSources = {
  transposed: Signal<boolean>;
  /** Rows before this page, so the row numbers' width fits the last one. */
  rowOffset: Signal<number>;
  /** Page rows plus inserted rows. */
  recordCount: Signal<number>;
  /** Whether rows can be added, which gives the transposed grid its Add Row column. */
  canEdit: Signal<boolean>;
  /** The widths of the result's visible columns, in order. */
  visibleWidths: Signal<readonly number[]>;
  transposedWidths: TransposedWidths;
};
