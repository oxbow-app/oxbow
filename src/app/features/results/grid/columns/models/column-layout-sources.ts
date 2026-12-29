import { ModelSignal, Signal } from '@angular/core';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { ColumnLayout } from '@results/grid/columns/models/column-layout';

/** What a `GridColumnLayout` reads and writes. */
export type ColumnLayoutSources = {
  columns: Signal<readonly ColumnMeta[]>;
  /** The grid's layout model, bound by the owner to keep it per tab. */
  layout: ModelSignal<ColumnLayout>;
  /** Each column's width in pixels, hidden ones included. */
  widths: Signal<readonly number[]>;
};
