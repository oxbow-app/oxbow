import { TableSessionContext } from '@table-tabs/models/table-session-context';

/**
 * The row-count part of a `TableSessionContext` for tests that do not count: every count answers 0.
 */
export const NO_ROW_COUNTS: Pick<TableSessionContext, 'rowsIpc' | 'newCountId'> = {
  rowsIpc: {
    countRows: () => Promise.resolve({ rows: 0 }),
    cancelRowCount: () => Promise.resolve(),
  },
  newCountId: () => 'count-1',
};
