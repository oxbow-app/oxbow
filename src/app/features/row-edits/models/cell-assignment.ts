import { GridValue } from '@shared/cells/grid-value';

/**
 * A new value for one cell (`undefined`: its column default); `row` counts the page's rows first, then the
 * inserted ones.
 */
export type CellAssignment = {
  row: number;
  col: number;
  cell: GridValue;
};
