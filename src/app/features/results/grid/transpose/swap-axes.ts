import { CellPosition } from '@results/grid/selection/models/cell-position';

/** The same cell seen in the other orientation: a record's row becomes a column and a field's column a row. */
export function swapAxes(position: CellPosition): CellPosition {
  return { row: position.col, col: position.row };
}
