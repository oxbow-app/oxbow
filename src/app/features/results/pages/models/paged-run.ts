import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { FetchMoreRun } from '@results/pages/models/fetch-more-run';

/** The part of a `QueryRun` the page controls read and drive; tests pass a fake with the same shape. */
export type PagedRun = Pick<
  QueryRun,
  | 'status'
  | 'pageIndex'
  | 'pageCount'
  | 'pageSize'
  | 'rangeStart'
  | 'rangeEnd'
  | 'rowsBuffered'
  | 'hasNext'
  | 'hasPrevious'
  | 'loadingPage'
  | 'pageError'
  | 'nextPage'
  | 'previousPage'
  | 'goToPage'
  | 'setPageSize'
> &
  FetchMoreRun;
