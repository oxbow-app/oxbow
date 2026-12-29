import { computed, linkedSignal } from '@angular/core';
import { Cell } from '@core/ipc/common/cell';
import { ColumnValue, PendingChange } from '@row-edits/ipc/pending-change';
import { cellsEqual } from '@shared/cells/cells-equal';
import { GridValue } from '@shared/cells/grid-value';
import { CellAssignment } from '@row-edits/models/cell-assignment';
import { EditBufferSources } from '@row-edits/models/edit-buffer-sources';
import { EditState, InsertedRow, RowEdits } from '@row-edits/models/edit-state';
import { likeOriginal } from './like-original';
import { sameValue } from './same-value';

const EMPTY_STATE: EditState = { edits: new Map(), deleted: new Set(), inserted: [] };

/**
 * The grid's pending edits for one page, as signals, turned into `PendingChange[]` for `RowEditsIpcService.applyEdits`.
 *
 * Rows are addressed by one index: the page's rows first (`0..rows.length - 1`), then the inserted rows in the
 * order they were added. Edits are kept per cell and dropped as soon as a cell is set back to its original
 * value. A deleted row keeps its edits, so undoing the delete brings them back, but only the delete is sent.
 *
 * Updates and deletes find their row by the primary key with its *original* values, so editing a key column
 * works. The buffer empties itself when the page's rows or columns change (another page, a reload after save).
 */
export class EditBuffer {
  private readonly state = linkedSignal({
    source: () => ({ rows: this.sources.rows(), columns: this.sources.columns() }),
    computation: (): EditState => EMPTY_STATE,
  });

  /** Edited cells of the page's rows, by row index. */
  readonly edits = computed(() => this.state().edits);
  /** Page rows marked for delete. */
  readonly deleted = computed(() => this.state().deleted);
  /** Rows added in the grid, after the page's rows. */
  readonly inserted = computed(() => this.state().inserted);
  /** Page rows plus inserted rows. */
  readonly rowCount = computed(() => this.sources.rows().length + this.state().inserted.length);

  /** Column indexes of the primary key, or `null` when a key column is missing from the result. */
  readonly keyIndexes = computed<readonly number[] | null>(() => {
    const names = this.sources.columns().map((column) => column.name);
    const keys = this.sources.keyColumns();
    if (keys.length === 0) {
      return null;
    }
    const indexes = keys.map((key) => names.indexOf(key));
    return indexes.includes(-1) ? null : indexes;
  });
  /** Whether rows can be told apart for an update or a delete: every key column is in the result. */
  readonly canEdit = computed(() => this.keyIndexes() !== null);

  /** Rows that change: each updated, deleted or inserted row counts once. */
  readonly changeCount = computed(() => {
    const { edits, deleted, inserted } = this.state();
    const updated = [...edits.keys()].filter((row) => !deleted.has(row)).length;
    return updated + deleted.size + inserted.length;
  });
  readonly hasChanges = computed(() => this.changeCount() > 0);

  /**
   * The changes in the order they should run: deletes first (they free unique values), then updates, then
   * inserts. An inserted row with no value set is an insert without values, a row of column defaults.
   */
  readonly changes = computed<PendingChange[]>(() => {
    const { edits, deleted, inserted } = this.state();
    const deletes: PendingChange[] = [...deleted]
      .sort((a, b) => a - b)
      .map((row) => ({ kind: 'delete', key: this.keyOf(row) }));
    const updates: PendingChange[] = [...edits.entries()]
      .filter(([row]) => !deleted.has(row))
      .sort(([a], [b]) => a - b)
      .map(([row, cells]) => this.update(row, cells));
    const inserts: PendingChange[] = inserted.map((row) => ({
      kind: 'insert',
      values: this.insertValues(row),
    }));
    return [...deletes, ...updates, ...inserts];
  });

  constructor(private readonly sources: EditBufferSources) {}

  /** The value a cell shows now: its edit (`undefined`: the column default), the inserted value, or the original. */
  valueAt(row: number, col: number): GridValue {
    const pageRows = this.sources.rows();
    if (row >= pageRows.length) {
      return this.state().inserted[row - pageRows.length]?.values[col];
    }
    const rowEdits = this.state().edits.get(row);
    return rowEdits?.has(col) ? rowEdits.get(col) : pageRows[row]?.[col];
  }

  /** The value a cell had when the page loaded; `undefined` for inserted rows. */
  originalAt(row: number, col: number): Cell | undefined {
    return this.sources.rows()[row]?.[col];
  }

  isInserted(row: number): boolean {
    return row >= this.sources.rows().length && row < this.rowCount();
  }

  setCell(row: number, col: number, cell: Cell): void {
    this.setCells([{ row, col, cell }]);
  }

  /** Whether a cell of this row can go back to its column default: any row but one marked for delete. */
  canSetDefault(row: number): boolean {
    return row >= 0 && row < this.rowCount() && !this.state().deleted.has(row);
  }

  /** Puts a cell back to its column default: an inserted row leaves it out, an existing one sets `DEFAULT`. */
  setDefault(row: number, col: number): void {
    this.state.update((state) => this.assign(state, { row, col, cell: undefined }));
  }

  /**
   * The change this row would save if the cell were set to `value` (`undefined`: the column default of an
   * inserted row), with the row's other edits; `null` when the row would not change. Nothing is set.
   */
  changeWith(row: number, col: number, value: GridValue): PendingChange | null {
    const state = this.state();
    const pageCount = this.sources.rows().length;
    if (row >= pageCount) {
      const target = this.assign(state, { row, col, cell: value }).inserted[row - pageCount];
      return target === undefined ? null : { kind: 'insert', values: this.insertValues(target) };
    }
    if (state.deleted.has(row)) {
      return null;
    }
    const cells = this.assign(state, { row, col, cell: value }).edits.get(row);
    return cells === undefined ? null : this.update(row, cells);
  }

  /**
   * Sets several cells in one change. Cells of deleted rows are left alone. Each map and row it touches is copied
   * once, not once per cell, so Set NULL over a large selection stays linear.
   */
  setCells(assignments: readonly CellAssignment[]): void {
    this.state.update((state) => this.assignAll(state, assignments));
  }

  /**
   * Toggles the delete mark of these rows: if every page row among them is already marked, they are unmarked;
   * otherwise they are all marked. Inserted rows among them are removed.
   */
  toggleDeleted(rows: readonly number[]): void {
    const pageCount = this.sources.rows().length;
    const pageRows = rows.filter((row) => row >= 0 && row < pageCount);
    const insertedRows = new Set(
      rows.filter((row) => row >= pageCount).map((row) => row - pageCount),
    );
    this.state.update((state) => {
      const allDeleted = pageRows.length > 0 && pageRows.every((row) => state.deleted.has(row));
      const deleted = new Set(state.deleted);
      pageRows.forEach((row) => (allDeleted ? deleted.delete(row) : deleted.add(row)));
      const inserted = state.inserted.filter((_, index) => !insertedRows.has(index));
      return { ...state, deleted, inserted };
    });
  }

  /** Appends an empty inserted row and returns its row index. */
  addRow(): number {
    const columnCount = this.sources.columns().length;
    const row: InsertedRow = { values: Array.from({ length: columnCount }, () => undefined) };
    this.state.update((state) => ({ ...state, inserted: [...state.inserted, row] }));
    return this.rowCount() - 1;
  }

  /** Drops every pending change. */
  discard(): void {
    this.state.set(EMPTY_STATE);
  }

  /**
   * Adds changes made outside the grid (an agent's proposal) to the pending edits, in one step: an update or
   * delete finds its row on this page by its primary key, an insert becomes a new row. Returns how many
   * changes were left out because their row or a column is not on this page.
   */
  load(changes: readonly PendingChange[]): number {
    const columns = this.sources.columns();
    const rows = this.sources.rows();
    const columnOf = (name: string): number => columns.findIndex((column) => column.name === name);
    const rowOf = (key: readonly ColumnValue[]): number =>
      this.keyIndexes() === null
        ? -1
        : rows.findIndex((row) =>
            key.every(([name, cell]) => sameValue(row[columnOf(name)], cell)),
          );
    let missing = 0;
    let state = this.state();
    for (const change of changes) {
      if (change.kind === 'insert') {
        if (change.values.some(([name]) => columnOf(name) === -1)) {
          missing++;
          continue;
        }
        const values = columns.map(
          (column) => change.values.find(([name]) => name === column.name)?.[1],
        );
        state = { ...state, inserted: [...state.inserted, { values }] };
        continue;
      }
      const row = rowOf(change.key);
      if (row === -1) {
        missing++;
        continue;
      }
      if (change.kind === 'delete') {
        state = { ...state, deleted: new Set([...state.deleted, row]) };
        continue;
      }
      const assignments: CellAssignment[] = [
        ...change.set.map(([name, cell]) => ({ row, col: columnOf(name), cell })),
        ...change.defaults.map((name) => ({ row, col: columnOf(name), cell: undefined })),
      ];
      if (assignments.some(({ col }) => col === -1)) {
        missing++;
        continue;
      }
      state = assignments.reduce(
        (next, { col, cell }) =>
          this.assign(next, {
            row,
            col,
            cell: cell === undefined ? undefined : likeOriginal(rows[row][col], cell),
          }),
        state,
      );
    }
    this.state.set(state);
    return missing;
  }

  private assignAll(state: EditState, assignments: readonly CellAssignment[]): EditState {
    const pageCount = this.sources.rows().length;
    const editedRows = new Map<number, Map<number, GridValue>>();
    const insertedValues = new Map<number, GridValue[]>();
    for (const assignment of assignments) {
      if (!this.canAssign(state, assignment)) {
        continue;
      }
      const { row, col, cell } = assignment;
      if (row >= pageCount) {
        const index = row - pageCount;
        const values = insertedValues.get(index) ?? [...state.inserted[index].values];
        values[col] = cell;
        insertedValues.set(index, values);
        continue;
      }
      const rowEdits = editedRows.get(row) ?? new Map(state.edits.get(row));
      editedRows.set(row, rowEdits);
      setEdit(rowEdits, this.sources.rows()[row][col], col, cell);
    }
    if (editedRows.size === 0 && insertedValues.size === 0) {
      return state;
    }
    return {
      ...state,
      edits: editedRows.size === 0 ? state.edits : withRowEdits(state.edits, editedRows),
      inserted:
        insertedValues.size === 0
          ? state.inserted
          : state.inserted.map((row, index) => {
              const values = insertedValues.get(index);
              return values === undefined ? row : { values };
            }),
    };
  }

  /** Whether the cell exists and can change: a column of the result, in an inserted row or a page row not deleted. */
  private canAssign(state: EditState, { row, col }: CellAssignment): boolean {
    const pageRows = this.sources.rows();
    if (col < 0 || col >= this.sources.columns().length) {
      return false;
    }
    if (row >= pageRows.length) {
      return state.inserted[row - pageRows.length] !== undefined;
    }
    return pageRows[row]?.[col] !== undefined && !state.deleted.has(row);
  }

  private assign(state: EditState, assignment: CellAssignment): EditState {
    return this.assignAll(state, [assignment]);
  }

  private keyOf(row: number): ColumnValue[] {
    const indexes = this.keyIndexes();
    if (indexes === null) {
      throw new Error(
        'EditBuffer: the primary key columns are not all in the result, rows cannot be found.',
      );
    }
    const columns = this.sources.columns();
    const original = this.sources.rows()[row];
    return indexes.map((col) => [columns[col].name, original[col]]);
  }

  /** The update of a page row: its new values, and the columns set back to their default. */
  private update(row: number, cells: RowEdits): PendingChange {
    const columns = this.sources.columns();
    const sorted = [...cells.entries()].sort(([a], [b]) => a - b);
    return {
      kind: 'update',
      key: this.keyOf(row),
      set: sorted.flatMap(([col, cell]): ColumnValue[] =>
        cell === undefined ? [] : [[columns[col].name, cell]],
      ),
      defaults: sorted.flatMap(([col, cell]) => (cell === undefined ? [columns[col].name] : [])),
    };
  }

  private insertValues(row: InsertedRow): ColumnValue[] {
    const columns = this.sources.columns();
    return row.values.flatMap((value, col): ColumnValue[] =>
      value === undefined ? [] : [[columns[col].name, value]],
    );
  }
}

/** Keeps `cell` as the edit of column `col`, or drops the edit when it is the original value again. */
function setEdit(
  rowEdits: Map<number, GridValue>,
  original: Cell,
  col: number,
  cell: GridValue,
): void {
  if (cell !== undefined && cellsEqual(original, cell)) {
    rowEdits.delete(col);
    return;
  }
  rowEdits.set(col, cell);
}

/** `edits` with these rows' edits in place of theirs; a row left with no edits is dropped. */
function withRowEdits(
  edits: ReadonlyMap<number, RowEdits>,
  changed: ReadonlyMap<number, RowEdits>,
): ReadonlyMap<number, RowEdits> {
  const next = new Map(edits);
  changed.forEach((rowEdits, row) => {
    if (rowEdits.size === 0) {
      next.delete(row);
      return;
    }
    next.set(row, rowEdits);
  });
  return next;
}
