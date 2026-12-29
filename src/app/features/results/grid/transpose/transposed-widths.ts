import { linkedSignal } from '@angular/core';
import { defaultFieldWidth } from '@results/grid/columns/default-field-width';
import { defaultRecordWidth } from '@results/grid/columns/default-record-width';
import { TransposedWidthSources } from '@results/grid/transpose/models/transposed-width-sources';

/**
 * The column widths of the transposed grid: the first column, with the labels of the result's columns, and
 * one column per record. Both can be dragged. A new page starts from the defaults again; adding a record
 * keeps the widths already set.
 */
export class TransposedWidths {
  /** The first column's width. */
  readonly field = linkedSignal(() => defaultFieldWidth(this.sources.columns()));
  /** Each record column's width. */
  readonly records = linkedSignal({
    source: () => ({
      rows: this.sources.rows(),
      count: this.sources.recordCount(),
      width: defaultRecordWidth(this.sources.columns(), this.sources.fontSize()),
    }),
    computation: (source, previous): readonly number[] => {
      const kept =
        previous !== undefined &&
        previous.source.rows === source.rows &&
        previous.source.width === source.width
          ? previous.value
          : [];
      return Array.from({ length: source.count }, (_, record) => kept[record] ?? source.width);
    },
  });

  constructor(private readonly sources: TransposedWidthSources) {}

  resizeRecord(record: number, width: number): void {
    this.records.update((widths) =>
      widths.map((current, index) => (index === record ? width : current)),
    );
  }
}
