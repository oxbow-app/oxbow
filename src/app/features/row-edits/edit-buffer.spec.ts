import { signal } from '@angular/core';
import { Cell } from '@core/ipc/common/cell';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { Row } from '@core/ipc/common/row';
import { EditBuffer } from './edit-buffer';
import { makeColumn } from '@core/ipc/testing/make-column';

const int = (value: number): Cell => ({ type: 'int', value });
const text = (value: string): Cell => ({ type: 'text', value });
const NULL: Cell = { type: 'null' };

function setup(options: { columns?: ColumnMeta[]; rows?: Row[]; keyColumns?: string[] } = {}): {
  buffer: EditBuffer;
  rows: ReturnType<typeof signal<readonly Row[]>>;
  columns: ReturnType<typeof signal<readonly ColumnMeta[]>>;
} {
  const columns = signal<readonly ColumnMeta[]>(
    options.columns ?? [
      makeColumn('id', 'int4', { isPrimaryKey: true }),
      makeColumn('name'),
      makeColumn('note'),
    ],
  );
  const rows = signal<readonly Row[]>(
    options.rows ?? [
      [int(1), text('Lucía'), NULL],
      [int(2), text('Mateo'), text('vip')],
      [int(3), text('Valentina'), NULL],
    ],
  );
  const keyColumns = signal<readonly string[]>(options.keyColumns ?? ['id']);
  return { buffer: new EditBuffer({ columns, rows, keyColumns }), rows, columns };
}

describe('EditBuffer', () => {
  it('starts with no changes', () => {
    const { buffer } = setup();
    expect(buffer.changes()).toEqual([]);
    expect(buffer.changeCount()).toBe(0);
    expect(buffer.hasChanges()).toBe(false);
    expect(buffer.canEdit()).toBe(true);
  });

  it('turns an edit into an update keyed by the primary key', () => {
    const { buffer } = setup();
    buffer.setCell(1, 1, text('Mateo Rojas'));
    expect(buffer.changes()).toEqual([
      { kind: 'update', key: [['id', int(2)]], set: [['name', text('Mateo Rojas')]], defaults: [] },
    ]);
    expect(buffer.valueAt(1, 1)).toEqual(text('Mateo Rojas'));
    expect(buffer.originalAt(1, 1)).toEqual(text('Mateo'));
    expect(buffer.changeCount()).toBe(1);
  });

  it('collects several edits of one row into one update, in column order', () => {
    const { buffer } = setup();
    buffer.setCell(0, 2, text('late'));
    buffer.setCell(0, 1, text('Lucía F.'));
    expect(buffer.changes()).toEqual([
      {
        kind: 'update',
        key: [['id', int(1)]],
        set: [
          ['name', text('Lucía F.')],
          ['note', text('late')],
        ],
        defaults: [],
      },
    ]);
    expect(buffer.changeCount()).toBe(1);
  });

  it('keeps only the last value when a cell is edited twice', () => {
    const { buffer } = setup();
    buffer.setCell(0, 1, text('A'));
    buffer.setCell(0, 1, text('B'));
    expect(buffer.changes()).toEqual([
      { kind: 'update', key: [['id', int(1)]], set: [['name', text('B')]], defaults: [] },
    ]);
  });

  it('drops the change when a cell is edited back to its original value', () => {
    const { buffer } = setup();
    buffer.setCell(0, 1, text('Other'));
    buffer.setCell(0, 1, text('Lucía'));
    expect(buffer.changes()).toEqual([]);
    expect(buffer.edits().size).toBe(0);
    expect(buffer.hasChanges()).toBe(false);
  });

  it('treats an int given as a string like the same int', () => {
    const { buffer } = setup();
    buffer.setCell(0, 0, { type: 'int', value: '1' });
    expect(buffer.changes()).toEqual([]);
  });

  it('keys an edit of a key column by the original key', () => {
    const { buffer } = setup();
    buffer.setCell(2, 0, int(30));
    expect(buffer.changes()).toEqual([
      { kind: 'update', key: [['id', int(3)]], set: [['id', int(30)]], defaults: [] },
    ]);
  });

  describe('NULL', () => {
    it('sets a value to NULL', () => {
      const { buffer } = setup();
      buffer.setCell(1, 2, NULL);
      expect(buffer.changes()).toEqual([
        { kind: 'update', key: [['id', int(2)]], set: [['note', NULL]], defaults: [] },
      ]);
    });

    it('sets NULL to a value, and to an empty string, which is not NULL', () => {
      const { buffer } = setup();
      buffer.setCell(0, 2, text(''));
      expect(buffer.changes()).toEqual([
        { kind: 'update', key: [['id', int(1)]], set: [['note', text('')]], defaults: [] },
      ]);
    });

    it('ignores NULL set on a NULL cell', () => {
      const { buffer } = setup();
      buffer.setCell(0, 2, NULL);
      expect(buffer.changes()).toEqual([]);
    });

    it('sends a NULL key value as it is, for the backend to reject', () => {
      const { buffer } = setup({ rows: [[NULL, text('x'), NULL]] });
      buffer.setCell(0, 1, text('y'));
      expect(buffer.changes()).toEqual([
        { kind: 'update', key: [['id', NULL]], set: [['name', text('y')]], defaults: [] },
      ]);
    });
  });

  describe('deletes', () => {
    it('marks a row deleted and sends a delete', () => {
      const { buffer } = setup();
      buffer.toggleDeleted([1]);
      expect(buffer.deleted().has(1)).toBe(true);
      expect(buffer.changes()).toEqual([{ kind: 'delete', key: [['id', int(2)]] }]);
    });

    it('sends only the delete for an edited row, and brings the edits back when the delete is undone', () => {
      const { buffer } = setup();
      buffer.setCell(1, 1, text('Edited'));
      buffer.toggleDeleted([1]);
      expect(buffer.changes()).toEqual([{ kind: 'delete', key: [['id', int(2)]] }]);
      expect(buffer.changeCount()).toBe(1);

      buffer.toggleDeleted([1]);
      expect(buffer.changes()).toEqual([
        { kind: 'update', key: [['id', int(2)]], set: [['name', text('Edited')]], defaults: [] },
      ]);
    });

    it('keys the delete of a row whose key was edited by the original key', () => {
      const { buffer } = setup();
      buffer.setCell(0, 0, int(100));
      buffer.toggleDeleted([0]);
      expect(buffer.changes()).toEqual([{ kind: 'delete', key: [['id', int(1)]] }]);
    });

    it('marks all rows when only some are marked, and unmarks them when all are', () => {
      const { buffer } = setup();
      buffer.toggleDeleted([0]);
      buffer.toggleDeleted([0, 1]);
      expect([...buffer.deleted()].sort()).toEqual([0, 1]);
      buffer.toggleDeleted([0, 1]);
      expect(buffer.deleted().size).toBe(0);
    });

    it('does not edit a deleted row', () => {
      const { buffer } = setup();
      buffer.toggleDeleted([0]);
      buffer.setCell(0, 1, text('ignored'));
      buffer.toggleDeleted([0]);
      expect(buffer.changes()).toEqual([]);
    });
  });

  describe('changeWith', () => {
    it('is the row update with the value, keeping the row’s other edits, without setting it', () => {
      const { buffer } = setup();
      buffer.setCell(1, 2, NULL);
      expect(buffer.changeWith(1, 1, text('Mateo Rojas'))).toEqual({
        kind: 'update',
        key: [['id', int(2)]],
        set: [
          ['name', text('Mateo Rojas')],
          ['note', NULL],
        ],
        defaults: [],
      });
      expect(buffer.valueAt(1, 1)).toEqual(text('Mateo'));
    });

    it('is null when the row would not change, or is marked for delete', () => {
      const { buffer } = setup();
      expect(buffer.changeWith(0, 1, text('Lucía'))).toBeNull();
      buffer.toggleDeleted([2]);
      expect(buffer.changeWith(2, 1, text('x'))).toBeNull();
    });

    it('is the insert of an inserted row, and the default leaves a column out', () => {
      const { buffer } = setup();
      const row = buffer.addRow();
      buffer.setCell(row, 1, text('Isidora'));
      expect(buffer.changeWith(row, 2, text('new'))).toEqual({
        kind: 'insert',
        values: [
          ['name', text('Isidora')],
          ['note', text('new')],
        ],
      });
      expect(buffer.changeWith(row, 1, undefined)).toEqual({ kind: 'insert', values: [] });
    });
  });

  describe('inserts', () => {
    it('puts an inserted cell back to its default by leaving it out', () => {
      const { buffer } = setup();
      const row = buffer.addRow();
      buffer.setCell(row, 1, text('Isidora'));
      buffer.setDefault(row, 1);
      expect(buffer.valueAt(row, 1)).toBeUndefined();
    });

    it('sets a cell of an existing row to DEFAULT, alongside its other edits', () => {
      const { buffer } = setup();
      buffer.setCell(0, 2, text('vip'));
      buffer.setDefault(0, 1);

      expect(buffer.valueAt(0, 1)).toBeUndefined();
      expect(buffer.changes()).toEqual([
        {
          kind: 'update',
          key: [['id', { type: 'int', value: 1 }]],
          set: [['note', text('vip')]],
          defaults: ['name'],
        },
      ]);
      // A new value replaces the default again.
      buffer.setCell(0, 1, text('Ana'));
      expect(buffer.changes()[0]).toMatchObject({
        set: [
          ['name', text('Ana')],
          ['note', text('vip')],
        ],
        defaults: [],
      });
    });

    it('cannot set a default in a row marked for delete', () => {
      const { buffer } = setup();
      buffer.toggleDeleted([0]);
      expect(buffer.canSetDefault(0)).toBe(false);
      buffer.setDefault(0, 1);
      expect(buffer.valueAt(0, 1)).toEqual(text('Lucía'));
    });

    it('appends an inserted row after the page rows', () => {
      const { buffer } = setup();
      const row = buffer.addRow();
      expect(row).toBe(3);
      expect(buffer.rowCount()).toBe(4);
      expect(buffer.isInserted(3)).toBe(true);
      expect(buffer.isInserted(2)).toBe(false);
      expect(buffer.valueAt(3, 0)).toBeUndefined();
    });

    it('sends only the values that were set, leaving the rest to their defaults', () => {
      const { buffer } = setup();
      const row = buffer.addRow();
      buffer.setCell(row, 1, text('Isidora'));
      buffer.setCell(row, 2, NULL);
      expect(buffer.changes()).toEqual([
        {
          kind: 'insert',
          values: [
            ['name', text('Isidora')],
            ['note', NULL],
          ],
        },
      ]);
    });

    it('re-edits an inserted row', () => {
      const { buffer } = setup();
      const row = buffer.addRow();
      buffer.setCell(row, 1, text('first'));
      buffer.setCell(row, 1, text('second'));
      expect(buffer.changes()).toEqual([{ kind: 'insert', values: [['name', text('second')]] }]);
      expect(buffer.valueAt(row, 1)).toEqual(text('second'));
    });

    it('sends an empty inserted row as an insert of column defaults', () => {
      const { buffer } = setup();
      buffer.addRow();
      expect(buffer.changeCount()).toBe(1);
      expect(buffer.changes()).toEqual([{ kind: 'insert', values: [] }]);
    });

    it('removes an inserted row when it is deleted', () => {
      const { buffer } = setup();
      const first = buffer.addRow();
      const second = buffer.addRow();
      buffer.setCell(first, 1, text('a'));
      buffer.setCell(second, 1, text('b'));
      buffer.toggleDeleted([first]);
      expect(buffer.rowCount()).toBe(4);
      expect(buffer.changes()).toEqual([{ kind: 'insert', values: [['name', text('b')]] }]);
    });
  });

  it('orders deletes, then updates, then inserts', () => {
    const { buffer } = setup();
    const row = buffer.addRow();
    buffer.setCell(row, 1, text('new'));
    buffer.setCell(2, 1, text('edited'));
    buffer.toggleDeleted([0]);
    expect(buffer.changes().map((change) => change.kind)).toEqual(['delete', 'update', 'insert']);
    expect(buffer.changeCount()).toBe(3);
  });

  describe('composite keys', () => {
    const columns = [
      makeColumn('tenant', 'int4', { isPrimaryKey: true }),
      makeColumn('name'),
      makeColumn('id', 'int4', { isPrimaryKey: true }),
    ];
    const rows: Row[] = [[int(7), text('a'), int(1)]];

    it('sends every key column, in key order, with the original values', () => {
      const { buffer } = setup({ columns, rows, keyColumns: ['id', 'tenant'] });
      buffer.setCell(0, 2, int(2));
      buffer.setCell(0, 1, text('b'));
      expect(buffer.changes()).toEqual([
        {
          kind: 'update',
          key: [
            ['id', int(1)],
            ['tenant', int(7)],
          ],
          set: [
            ['name', text('b')],
            ['id', int(2)],
          ],
          defaults: [],
        },
      ]);
    });

    it('cannot edit when a key column is missing from the result', () => {
      const { buffer } = setup({ columns, rows, keyColumns: ['tenant', 'missing'] });
      expect(buffer.canEdit()).toBe(false);
      expect(buffer.keyIndexes()).toBeNull();
    });

    it('cannot edit without key columns', () => {
      const { buffer } = setup({ keyColumns: [] });
      expect(buffer.canEdit()).toBe(false);
    });
  });

  it('sets several cells in one change', () => {
    const { buffer } = setup();
    buffer.setCells([
      { row: 0, col: 1, cell: NULL },
      { row: 1, col: 1, cell: NULL },
    ]);
    expect(buffer.changeCount()).toBe(2);
  });

  it('sets several cells of the same rows, page and inserted, keeping the rows it does not touch', () => {
    const { buffer } = setup();
    buffer.setCell(2, 1, text('kept'));
    const untouched = buffer.edits().get(2);
    const inserted = buffer.addRow();
    buffer.setCells([
      { row: 0, col: 1, cell: NULL },
      { row: 0, col: 2, cell: text('a') },
      { row: 0, col: 2, cell: NULL },
      { row: inserted, col: 1, cell: text('new') },
      { row: inserted, col: 2, cell: text('row') },
    ]);

    expect([...(buffer.edits().get(0) ?? [])]).toEqual([[1, NULL]]);
    expect(buffer.edits().get(2)).toBe(untouched);
    expect(buffer.inserted()[0].values).toEqual([undefined, text('new'), text('row')]);
  });

  it('ignores cells outside the page', () => {
    const { buffer } = setup();
    buffer.setCell(0, 9, text('x'));
    buffer.setCell(99, 0, text('x'));
    expect(buffer.hasChanges()).toBe(false);
  });

  it('empties when the page rows change', () => {
    const { buffer, rows } = setup();
    buffer.setCell(0, 1, text('x'));
    buffer.addRow();
    rows.set([[int(10), text('next page'), NULL]]);
    expect(buffer.hasChanges()).toBe(false);
    expect(buffer.rowCount()).toBe(1);
  });

  it('discards every change', () => {
    const { buffer } = setup();
    buffer.setCell(0, 1, text('x'));
    buffer.toggleDeleted([1]);
    buffer.addRow();
    buffer.discard();
    expect(buffer.changes()).toEqual([]);
    expect(buffer.rowCount()).toBe(3);
  });

  describe('load (an agent proposal)', () => {
    it('turns proposed changes into the same pending edits the grid saves', () => {
      const { buffer } = setup();
      const missing = buffer.load([
        { kind: 'update', key: [['id', int(1)]], set: [['note', text('checked')]], defaults: [] },
        { kind: 'insert', values: [['name', text('Emma')]] },
        { kind: 'delete', key: [['id', int(3)]] },
      ]);

      expect(missing).toBe(0);
      expect(buffer.changes()).toEqual([
        { kind: 'delete', key: [['id', int(3)]] },
        { kind: 'update', key: [['id', int(1)]], set: [['note', text('checked')]], defaults: [] },
        { kind: 'insert', values: [['name', text('Emma')]] },
      ]);
      expect(buffer.valueAt(0, 2)).toEqual(text('checked'));
      expect(buffer.isInserted(3)).toBe(true);
      expect(buffer.deleted().has(2)).toBe(true);
    });

    it('finds a row by a key that arrived as a string and keeps the page cell types', () => {
      const { buffer } = setup({
        columns: [makeColumn('id', 'int8', { isPrimaryKey: true }), makeColumn('at', 'timestamp')],
        rows: [
          [
            { type: 'int', value: '9007199254740993' },
            { type: 'timestampTz', value: 'x' },
          ],
        ],
      });
      buffer.load([
        {
          kind: 'update',
          key: [['id', { type: 'int', value: '9007199254740993' }]],
          set: [['at', { type: 'timestamp', value: '2026-10-24T10:00:00+00:00' }]],
          defaults: [],
        },
      ]);
      expect(buffer.valueAt(0, 1)).toEqual({
        type: 'timestampTz',
        value: '2026-10-24T10:00:00+00:00',
      });
    });

    it('leaves out and counts changes whose row or column is not on the page', () => {
      const { buffer } = setup();
      const missing = buffer.load([
        { kind: 'delete', key: [['id', int(99)]] },
        { kind: 'update', key: [['id', int(1)]], set: [['gone', text('x')]], defaults: [] },
        { kind: 'update', key: [['id', int(2)]], set: [['name', text('Mateo R.')]], defaults: [] },
      ]);
      expect(missing).toBe(2);
      expect(buffer.changeCount()).toBe(1);
    });

    it('discards a loaded proposal like any edit', () => {
      const { buffer } = setup();
      buffer.load([{ kind: 'delete', key: [['id', int(1)]] }]);
      buffer.discard();
      expect(buffer.hasChanges()).toBe(false);
    });
  });
});
