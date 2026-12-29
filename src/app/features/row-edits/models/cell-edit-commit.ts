import { Cell } from '@core/ipc/common/cell';

/** What the cell editor popover hands back on Apply: a new value, or the column default (inserted rows only). */
export type CellEditCommit = { kind: 'value'; cell: Cell } | { kind: 'default' };
