import { computed } from '@angular/core';
import { GridTrackSources } from '@results/grid/columns/models/grid-track-sources';

/** CSS pixels per digit of the row-number column, plus its padding. */
const ROW_NUMBER_DIGIT = 8;
const ROW_NUMBER_PADDING = 20;
/** The transposed grid's last column, which holds the Add Row button. */
const ADD_RECORD_WIDTH = 36;

/** The width of every `<col>` of the grid, in either orientation, and of the table they add up to. */
export class GridTracks {
  private readonly rowNumberWidth = computed(() => {
    const digits = String(this.sources.rowOffset() + this.sources.recordCount()).length;
    return Math.max(2, digits) * ROW_NUMBER_DIGIT + ROW_NUMBER_PADDING;
  });
  /** The sticky first column: row numbers, or the column labels when transposed. */
  readonly lead = computed(() =>
    this.sources.transposed() ? this.sources.transposedWidths.field() : this.rowNumberWidth(),
  );
  /** Every `<col>` width, the sticky first column included. */
  readonly cols = computed(() => {
    if (!this.sources.transposed()) {
      return [this.rowNumberWidth(), ...this.sources.visibleWidths()];
    }
    const add = this.sources.canEdit() ? [ADD_RECORD_WIDTH] : [];
    const transposed = this.sources.transposedWidths;
    return [transposed.field(), ...transposed.records(), ...add];
  });
  readonly table = computed(() => this.cols().reduce((total, width) => total + width, 0));

  constructor(private readonly sources: GridTrackSources) {}
}
