import { signal } from '@angular/core';
import { GridSelection } from '@results/grid/selection/grid-selection';

describe('GridSelection', () => {
  const setup = (rows = 5, cols = 4) => {
    const size = signal({ rows, cols });
    return { size, selection: new GridSelection(size) };
  };

  it('starts on the first cell', () => {
    const { selection } = setup();
    expect(selection.active()).toEqual({ row: 0, col: 0 });
    expect(selection.range()).toEqual({ top: 0, bottom: 0, left: 0, right: 0 });
    expect(selection.isMultiple()).toBe(false);
  });

  it('moves and stops at the edges', () => {
    const { selection } = setup();
    selection.moveBy(-1, -1);
    expect(selection.active()).toEqual({ row: 0, col: 0 });
    selection.moveBy(10, 10);
    expect(selection.active()).toEqual({ row: 4, col: 3 });
  });

  it('extends a range from the anchor', () => {
    const { selection } = setup();
    selection.moveTo({ row: 1, col: 1 });
    selection.moveBy(2, 1, true);
    expect(selection.range()).toEqual({ top: 1, bottom: 3, left: 1, right: 2 });
    selection.moveTo({ row: 0, col: 0 }, true);
    expect(selection.range()).toEqual({ top: 0, bottom: 1, left: 0, right: 1 });
  });

  it('selects whole rows and columns', () => {
    const { selection } = setup();
    selection.selectRow(2);
    expect(selection.range()).toEqual({ top: 2, bottom: 2, left: 0, right: 3 });
    selection.selectRow(4, true);
    expect(selection.range()).toEqual({ top: 2, bottom: 4, left: 0, right: 3 });
    selection.selectColumn(1);
    expect(selection.range()).toEqual({ top: 0, bottom: 4, left: 1, right: 1 });
    expect(selection.mode()).toBe('columns');
  });

  it('selects everything and collapses back to the active cell', () => {
    const { selection } = setup();
    selection.moveTo({ row: 2, col: 2 });
    selection.selectAll();
    expect(selection.range()).toEqual({ top: 0, bottom: 4, left: 0, right: 3 });
    expect(selection.active()).toEqual({ row: 2, col: 2 });
    selection.collapse();
    expect(selection.range()).toEqual({ top: 2, bottom: 2, left: 2, right: 2 });
  });

  it('clamps to a smaller grid and is empty for an empty one', () => {
    const { selection, size } = setup();
    selection.moveTo({ row: 4, col: 3 });
    size.set({ rows: 2, cols: 2 });
    expect(selection.active()).toEqual({ row: 1, col: 1 });
    size.set({ rows: 0, cols: 2 });
    expect(selection.active()).toBeNull();
    expect(selection.range()).toBeNull();
  });

  it('derives per-row spans and whole-row and whole-column flags', () => {
    const { selection } = setup(3, 3);
    selection.moveTo({ row: 1, col: 1 });
    selection.moveBy(1, 1, true);
    expect(selection.rowSpans()).toEqual([null, { from: 1, to: 2 }, { from: 1, to: 2 }]);
    expect(selection.rowSpans()[1]).toBe(selection.rowSpans()[2]);
    expect(selection.wholeRows()).toEqual([false, false, false]);
    selection.selectRow(0);
    expect(selection.wholeRows()).toEqual([true, false, false]);
    selection.selectColumn(2);
    expect(selection.wholeColumns()).toEqual([false, false, true]);
  });

  it('keeps the span of the rows already selected while the selection grows down', () => {
    const { selection } = setup();
    selection.moveTo({ row: 0, col: 1 });
    selection.moveBy(1, 1, true);
    const span = selection.rowSpans()[0];
    selection.moveBy(1, 0, true);

    expect(selection.rowSpans()[0]).toBe(span);
    expect(selection.rowSpans()[2]).toBe(span);
  });
});
