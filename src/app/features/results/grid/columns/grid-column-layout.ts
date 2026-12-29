import { computed } from '@angular/core';
import { ColumnLayoutSources } from '@results/grid/columns/models/column-layout-sources';
import { sameItems } from '@results/grid/same-items';

/**
 * The grid's hidden and pinned columns, by index of the result. A hidden column stays in the DOM with
 * `display: none` (and loses its `<col>`), so cell indexes, the selection and the edit buffer are unchanged.
 * A pinned column scrolls with the others until it reaches the row numbers, then sticks there, after the
 * visible pinned columns before it; only the pinned ones take room, so pinning a column far to the right
 * leaves the rest free to scroll.
 * At least one column always stays visible.
 */
export class GridColumnLayout {
  /** Per column, whether it is hidden. */
  readonly hidden = computed(
    () => {
      const hidden = new Set(this.sources.layout().hidden);
      return this.sources.columns().map((column) => hidden.has(column.name));
    },
    { equal: sameItems },
  );
  readonly hasHidden = computed(() => this.hidden().some((hidden) => hidden));
  /** Per column, whether it is pinned. */
  readonly pinned = computed(
    () => {
      const pinned = new Set(this.sources.layout().pinned);
      return this.sources.columns().map((column) => pinned.has(column.name));
    },
    { equal: sameItems },
  );
  /**
   * Per column, its sticky `inset-inline-start` when pinned (after the row numbers, `--lead-width`), or
   * `null`. One array while neither the pins nor their widths change, so rows skip re-rendering.
   */
  readonly pinStarts = computed(
    () => {
      const pinned = this.pinned();
      const hidden = this.hidden();
      const widths = this.sources.widths();
      let start = 0;
      return hidden.map((isHidden, col) => {
        if (!pinned[col] || isHidden) {
          return null;
        }
        const value = `calc(var(--lead-width) + ${start}px)`;
        start += widths[col] ?? 0;
        return value;
      });
    },
    { equal: sameItems },
  );
  /** The last visible pinned column, which draws the edge the other columns scroll under; -1 for none. */
  readonly lastPinned = computed(() =>
    this.pinStarts().reduce((last, start, col) => (start === null ? last : col), -1),
  );
  /** How wide the visible pinned columns are together. */
  readonly pinnedWidth = computed(() => {
    const widths = this.sources.widths();
    return this.pinStarts().reduce(
      (total, start, col) => (start === null ? total : total + (widths[col] ?? 0)),
      0,
    );
  });
  /** The widths of the visible columns, for the `<col>` elements. */
  readonly visibleWidths = computed(() =>
    this.sources.widths().filter((_, col) => !this.hidden()[col]),
  );

  constructor(private readonly sources: ColumnLayoutSources) {}

  /** Whether this column can be hidden: it is shown and another one is too. */
  canHide(col: number): boolean {
    const hidden = this.hidden();
    return hidden[col] === false && hidden.filter((isHidden) => !isHidden).length > 1;
  }

  hide(col: number): void {
    const column = this.sources.columns()[col];
    if (column === undefined || !this.canHide(col)) {
      return;
    }
    this.sources.layout.update((layout) => ({
      ...layout,
      hidden: [...layout.hidden, column.name],
    }));
  }

  /** Shows a hidden column again (the column finder chose it). */
  show(col: number): void {
    const column = this.sources.columns()[col];
    if (column === undefined || !this.hidden()[col]) {
      return;
    }
    this.sources.layout.update((layout) => ({
      ...layout,
      hidden: layout.hidden.filter((name) => name !== column.name),
    }));
  }

  showAll(): void {
    this.sources.layout.update((layout) => ({ ...layout, hidden: [] }));
  }

  pin(col: number): void {
    const column = this.sources.columns()[col];
    if (column === undefined || this.pinned()[col]) {
      return;
    }
    this.sources.layout.update((layout) => ({
      ...layout,
      pinned: [...layout.pinned, column.name],
    }));
  }

  unpin(col: number): void {
    const column = this.sources.columns()[col];
    if (column === undefined) {
      return;
    }
    this.sources.layout.update((layout) => ({
      ...layout,
      pinned: layout.pinned.filter((name) => name !== column.name),
    }));
  }

  /**
   * The visible column `step` columns away from `col` (negative to the left), skipping hidden ones and
   * stopping at the last visible one on that side.
   */
  stepFrom(col: number, step: number): number {
    const direction = Math.sign(step);
    let current = col;
    for (let left = Math.abs(step); left > 0; left--) {
      const next = this.nearestVisible(current + direction, direction);
      if (next === null) {
        break;
      }
      current = next;
    }
    return current;
  }

  /** The first visible column from `col` going in `direction` (1 or -1), or the other way when none. */
  visibleFrom(col: number, direction: number): number {
    return this.nearestVisible(col, direction) ?? this.nearestVisible(col, -direction) ?? col;
  }

  private nearestVisible(col: number, direction: number): number | null {
    const hidden = this.hidden();
    const step = direction < 0 ? -1 : 1;
    for (let current = col; current >= 0 && current < hidden.length; current += step) {
      if (!hidden[current]) {
        return current;
      }
    }
    return null;
  }
}
