import { Signal } from '@angular/core';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { EditBuffer } from '@row-edits/edit-buffer';
import { CellRange } from '@results/grid/selection/models/cell-range';

/** What the edits on the whole selection read and change. */
export type SelectionEditSources = {
  columns: Signal<readonly ColumnMeta[]>;
  buffer: EditBuffer;
  /** The selected rectangle in records and columns of the result. */
  range: Signal<CellRange | null>;
  /** Whether an edit can start now: the grid is editable and not saving. */
  canChange: Signal<boolean>;
};
