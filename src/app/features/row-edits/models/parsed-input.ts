import { Cell } from '@core/ipc/common/cell';

/** The result of reading what the user typed into a cell: a value, or why it is not one. */
export type ParsedInput = { ok: true; cell: Cell } | { ok: false; message: string };
