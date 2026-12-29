import { Signal } from '@angular/core';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { Row } from '@core/ipc/common/row';

/** What an `EditBuffer` edits: the page's columns and rows, and the primary key columns by name. */
export type EditBufferSources = {
  columns: Signal<readonly ColumnMeta[]>;
  rows: Signal<readonly Row[]>;
  keyColumns: Signal<readonly string[]>;
};
