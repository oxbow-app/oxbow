import { CellPosition } from '@results/grid/selection/models/cell-position';
import { GridEdge } from '@results/grid/keyboard/models/grid-command';

/** The cell an edge jump lands on, from the active cell and the grid's last cell. */
export function edgePosition(
  edge: GridEdge,
  active: CellPosition,
  last: CellPosition,
): CellPosition {
  switch (edge) {
    case 'rowStart':
      return { row: active.row, col: 0 };
    case 'rowEnd':
      return { row: active.row, col: last.col };
    case 'columnStart':
      return { row: 0, col: active.col };
    case 'columnEnd':
      return { row: last.row, col: active.col };
    case 'gridStart':
      return { row: 0, col: 0 };
    case 'gridEnd':
      return last;
  }
}
