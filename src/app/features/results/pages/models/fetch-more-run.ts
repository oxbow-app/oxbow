import { QueryRun } from '@core/ipc/sessions/run/query-run';

/** The part of a `QueryRun` Fetch More reads and drives; tests pass a fake with the same shape. */
export type FetchMoreRun = Pick<
  QueryRun,
  | 'rowsBuffered'
  | 'truncated'
  | 'atMemoryLimit'
  | 'canFetchMore'
  | 'fetchingMore'
  | 'fetchMoreError'
  | 'fetchMore'
  | 'cancel'
  | 'sort'
>;
