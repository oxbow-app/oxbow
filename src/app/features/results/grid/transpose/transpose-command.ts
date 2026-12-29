import { GridCommand, GridEdge } from '@results/grid/keyboard/models/grid-command';

const SWAPPED_EDGES: Readonly<Record<GridEdge, GridEdge>> = {
  rowStart: 'columnStart',
  rowEnd: 'columnEnd',
  columnStart: 'rowStart',
  columnEnd: 'rowEnd',
  gridStart: 'gridStart',
  gridEnd: 'gridEnd',
};

/**
 * A command given on the transposed grid, in record and field terms: moves and edge jumps swap their axes,
 * and selecting the row on screen (a field) selects that column, and the reverse. Applying it twice gives the
 * command back. Page commands are turned into moves by the grid first, since their size depends on the screen.
 */
export function transposeCommand(command: GridCommand): GridCommand {
  switch (command.kind) {
    case 'move':
      return { ...command, rows: command.cols, cols: command.rows };
    case 'jump':
      return { ...command, edge: SWAPPED_EDGES[command.edge] };
    case 'selectRow':
      return { kind: 'selectColumn' };
    case 'selectColumn':
      return { kind: 'selectRow' };
    default:
      return command;
  }
}
