import { ForeignKey } from '@structure/ipc/table-structure';

/** The foreign keys of one table the grid's columns come from: its own, and the ones pointing at it. */
export type TableReferences = {
  /** The table, named as the grid's column sources name it. */
  schema: string;
  table: string;
  outgoing: readonly ForeignKey[];
  incoming: readonly ForeignKey[];
};
