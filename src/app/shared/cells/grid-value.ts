import { Cell } from '@core/ipc/common/cell';

/**
 * A value as the grid holds it: a `Cell`, or `undefined` for a column of an inserted row the user has not set,
 * which the database fills with its default.
 */
export type GridValue = Cell | undefined;
