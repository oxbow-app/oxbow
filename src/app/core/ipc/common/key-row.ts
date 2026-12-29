import { Cell } from '@core/ipc/common/cell';
import { ColumnMeta } from '@core/ipc/common/column-meta';

/** The row a key matches in its table, with the table's columns (Rust `sessions::KeyRow`). */
export type KeyRow = {
  columns: ColumnMeta[];
  /** null when no row has the key: the reference dangles. */
  values: Cell[] | null;
  /** More than one row has the key, and `values` is the first. */
  ambiguous: boolean;
};
