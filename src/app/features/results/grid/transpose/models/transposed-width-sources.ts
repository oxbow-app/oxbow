import { Signal } from '@angular/core';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { Row } from '@core/ipc/common/row';

/** What the transposed grid's column widths depend on. */
export type TransposedWidthSources = {
  columns: Signal<readonly ColumnMeta[]>;
  rows: Signal<readonly Row[]>;
  /** Page rows plus inserted rows: one record column each. */
  recordCount: Signal<number>;
  /** The grid's text size in pixels. */
  fontSize: Signal<number>;
};
