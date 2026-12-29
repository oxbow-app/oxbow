import { GridValue } from '@shared/cells/grid-value';

/** Everything the edit buffer holds, replaced as a whole on every change. Rows are indexes into the page. */
export type EditState = {
  readonly edits: ReadonlyMap<number, RowEdits>;
  readonly deleted: ReadonlySet<number>;
  readonly inserted: readonly InsertedRow[];
};

/** A row added in the grid, not yet saved. `undefined` values are left to the column default. */
export type InsertedRow = {
  readonly values: readonly GridValue[];
};

/**
 * The new values of one existing row, by column index; `undefined` sets the column back to its default. Only
 * cells that differ from the original are kept.
 */
export type RowEdits = ReadonlyMap<number, GridValue>;
