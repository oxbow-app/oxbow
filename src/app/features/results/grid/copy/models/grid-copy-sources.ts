import { Signal } from '@angular/core';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { EditBuffer } from '@row-edits/edit-buffer';
import { SqlPreviewSource } from '@row-edits/models/sql-preview-source';
import { CellRange } from '@results/grid/selection/models/cell-range';
import { ClipboardWriter } from '@shared/clipboard/clipboard-writer';

/** What copying from the grid reads. */
export type GridCopySources = {
  columns: Signal<readonly ColumnMeta[]>;
  /** The values as shown, unsaved edits included. */
  buffer: EditBuffer;
  /** The selected rectangle in records and columns of the result. */
  range: Signal<CellRange | null>;
  /** Whether the grid shows records as columns, which turns the copied text around too. */
  transposed: Signal<boolean>;
  /** Writes `INSERT` statements for Copy as SQL Insert; `null` when the grid has no table. */
  sqlPreview: Signal<SqlPreviewSource | null>;
  clipboard: ClipboardWriter;
};
