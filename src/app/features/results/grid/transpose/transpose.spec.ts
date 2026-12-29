import { signal } from '@angular/core';
import { Cell } from '@core/ipc/common/cell';
import { Row } from '@core/ipc/common/row';
import { RowEdits } from '@row-edits/models/edit-state';
import { fieldEdits } from '@results/grid/editing/field-edits';
import { fieldValues } from '@results/grid/selection/field-values';
import { GridCommand } from '@results/grid/keyboard/models/grid-command';
import { transposeCommand } from '@results/grid/transpose/transpose-command';
import { transposeMatrix } from '@results/grid/transpose/transpose-matrix';
import { TransposedWidths } from '@results/grid/transpose/transposed-widths';
import { makeColumn } from '@core/ipc/testing/make-column';

const int = (value: number): Cell => ({ type: 'int', value });

describe('transposeCommand', () => {
  it('swaps the axes of moves and edge jumps, and row and column selection', () => {
    expect(transposeCommand({ kind: 'move', rows: 1, cols: 0, extend: true })).toEqual({
      kind: 'move',
      rows: 0,
      cols: 1,
      extend: true,
    });
    expect(transposeCommand({ kind: 'jump', edge: 'rowEnd', extend: false })).toEqual({
      kind: 'jump',
      edge: 'columnEnd',
      extend: false,
    });
    expect(transposeCommand({ kind: 'jump', edge: 'gridEnd', extend: false }).kind).toBe('jump');
    expect(transposeCommand({ kind: 'selectRow' })).toEqual({ kind: 'selectColumn' });
    expect(transposeCommand({ kind: 'selectColumn' })).toEqual({ kind: 'selectRow' });
  });

  it('gives the command back when applied twice, and leaves the others alone', () => {
    const commands: GridCommand[] = [
      { kind: 'move', rows: -1, cols: 3, extend: false },
      { kind: 'jump', edge: 'columnStart', extend: true },
      { kind: 'jump', edge: 'gridStart', extend: false },
      { kind: 'copy' },
      { kind: 'toggleDelete' },
      { kind: 'type', text: 'x' },
    ];
    for (const command of commands) {
      expect(transposeCommand(transposeCommand(command))).toEqual(command);
    }
    expect(transposeCommand({ kind: 'copy' })).toEqual({ kind: 'copy' });
  });
});

describe('transposeMatrix', () => {
  it('turns rows into columns', () => {
    expect(
      transposeMatrix([
        [1, 2, 3],
        [4, 5, 6],
      ]),
    ).toEqual([
      [1, 4],
      [2, 5],
      [3, 6],
    ]);
    expect(transposeMatrix([])).toEqual([]);
  });
});

describe('fieldValues', () => {
  it('lists every record of each column, inserted records last', () => {
    const rows: Row[] = [
      [int(1), int(10)],
      [int(2), int(20)],
    ];
    expect(fieldValues(2, rows, [{ values: [undefined, int(30)] }])).toEqual([
      [int(1), int(2), undefined],
      [int(10), int(20), int(30)],
    ]);
  });

  it('keeps the array of each column whose values did not change', () => {
    const rows: Row[] = [[int(1), int(10)]];
    const before = fieldValues(2, rows, [{ values: [undefined, int(30)] }]);
    const after = fieldValues(2, rows, [{ values: [undefined, int(31)] }], before);

    expect(after[0]).toBe(before[0]);
    expect(after[1]).toEqual([int(10), int(31)]);
  });
});

describe('fieldEdits', () => {
  it('groups the edits by column and record, and keeps the maps of unchanged columns', () => {
    const a = int(7);
    const b = int(8);
    const first = fieldEdits(3, new Map<number, RowEdits>([[1, new Map([[0, a]])]]), undefined);
    expect(first[0]).toEqual(new Map([[1, a]]));
    expect(first[1]).toBeUndefined();

    const second = fieldEdits(
      3,
      new Map<number, RowEdits>([
        [1, new Map([[0, a]])],
        [4, new Map([[2, b]])],
      ]),
      first,
    );
    expect(second[0]).toBe(first[0]);
    expect(second[2]).toEqual(new Map([[4, b]]));
  });
});

describe('TransposedWidths', () => {
  it('starts every record at one width, keeps resized ones when a record is added, resets on a new page', () => {
    const columns = signal([makeColumn('id', 'int4'), makeColumn('paid_at', 'timestamptz')]);
    const rows = signal<Row[]>([[int(1)], [int(2)]]);
    const count = signal(2);
    const widths = new TransposedWidths({
      columns,
      rows,
      recordCount: count,
      fontSize: signal(13),
    });
    const start = widths.records();
    expect(start.length).toBe(2);
    expect(start[0]).toBe(start[1]);
    expect(widths.field()).toBeGreaterThanOrEqual(120);

    widths.resizeRecord(1, 150);
    count.set(3);
    expect(widths.records()).toEqual([start[0], 150, start[0]]);

    rows.set([[int(3)]]);
    count.set(1);
    expect(widths.records()).toEqual([start[0]]);
  });
});
