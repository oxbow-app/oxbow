import { CellDisplay } from '@results/cells/models/cell-display';

/** A column of the peeked row: its name and type, its value as the grid shows it, and whether it is in the key. */
export type PeekField = CellDisplay & {
  name: string;
  typeName: string;
  key: boolean;
};
