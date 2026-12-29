import { Cell } from '@core/ipc/common/cell';

/**
 * One pending grid edit (Rust `edits::PendingChange`). `key` holds the primary key columns and their
 * current values; an update's `defaults` are the columns set back to their default.
 */
export type PendingChange =
  | { kind: 'update'; key: ColumnValue[]; set: ColumnValue[]; defaults: string[] }
  | { kind: 'insert'; values: ColumnValue[] }
  | { kind: 'delete'; key: ColumnValue[] };

/** A column and its value; a two-element array on the wire (Rust `(String, Cell)`). */
export type ColumnValue = [column: string, value: Cell];
