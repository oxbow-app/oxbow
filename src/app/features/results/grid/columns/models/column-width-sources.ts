import { Signal } from '@angular/core';
import { ColumnMeta } from '@core/ipc/common/column-meta';

/** What the widths of the result's columns depend on. */
export type ColumnWidthSources = {
  columns: Signal<readonly ColumnMeta[]>;
  /** The grid's text size in pixels; changing it starts the widths over. */
  fontSize: Signal<number>;
};
