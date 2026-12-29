import { ColumnMeta } from '@core/ipc/common/column-meta';

/** What building the tree needs besides the schema itself. */
export type BuildContext = {
  /** Lower-cased filter text; empty when not filtering. */
  needle: string;
  /** Ids the user (or the defaults) expanded. */
  expanded: ReadonlySet<string>;
  columns: Readonly<Record<string, ColumnsState>>;
};

/** Where the lazy column load of one table stands. */
export type ColumnsState =
  { status: 'loading' } | { status: 'error' } | { status: 'loaded'; columns: ColumnMeta[] };
