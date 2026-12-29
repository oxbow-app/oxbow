import { IpcError } from '@core/ipc/errors/ipc-error';
import { SearchSummary } from '@data-search/ipc/search-summary';
import { SearchProgress } from './search-findings';

/** Where the tab's search is: not started, running (progress is null until the first table), failed or done. */
export type SearchRun =
  | { kind: 'idle' }
  | { kind: 'running'; searchId: string; progress: SearchProgress | null; stopping: boolean }
  | { kind: 'failed'; error: IpcError }
  | { kind: 'done'; summary: SearchSummary };
