import { ColumnValue } from '@row-edits/ipc/pending-change';
import { KeyRow } from '@core/ipc/common/key-row';
import { TableRef } from '@core/ipc/common/table-ref';

/** One column of a foreign key: the grid column holding its value here, and the column it matches there. */
export type LinkColumn = {
  col: number;
  column: string;
};

/**
 * A foreign key between the grid's rows and another table, placed on the grid's columns: every column of the
 * key on this side is in the grid.
 */
export type ReferenceLink = {
  /** The other table: the one the key points at (outgoing), or the one whose rows point here (incoming). */
  table: TableRef;
  /** The key's columns on this side, as the grid names them, to tell two keys to the same table apart. */
  columns: readonly string[];
  key: readonly LinkColumn[];
};

/** The foreign keys around the grid's rows: the ones its columns hold (`outgoing`), the ones pointing at them (`incoming`). */
export type ReferenceLinks = {
  outgoing: readonly ReferenceLink[];
  incoming: readonly ReferenceLink[];
};

/** The grid's links, with how to read the row a key points at. */
export type RowReferences = ReferenceLinks & {
  /** Reads the row a request points at, for the peek. */
  loadRow: (request: RowsRequest) => Promise<KeyRow>;
};

/** Rows to open in a table tab: the table, filtered by these key columns and values. */
export type RowsRequest = {
  table: TableRef;
  key: ColumnValue[];
};
