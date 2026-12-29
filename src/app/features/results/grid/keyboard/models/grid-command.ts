/** What a key press asks the grid to do. */
export type GridCommand =
  | { kind: 'move'; rows: number; cols: number; extend: boolean }
  | { kind: 'jump'; edge: GridEdge; extend: boolean }
  | { kind: 'page'; direction: 1 | -1; extend: boolean }
  | { kind: 'selectAll' }
  | { kind: 'selectRow' }
  | { kind: 'selectColumn' }
  | { kind: 'collapse' }
  | { kind: 'copy' }
  | { kind: 'edit' }
  | { kind: 'type'; text: string }
  | { kind: 'setNull' }
  | { kind: 'toggleDelete' }
  | { kind: 'findColumn' }
  | { kind: 'peek' };

/** A cell the grid can jump to: an end of the row or column, or a corner of the grid. */
export type GridEdge =
  'rowStart' | 'rowEnd' | 'columnStart' | 'columnEnd' | 'gridStart' | 'gridEnd';
