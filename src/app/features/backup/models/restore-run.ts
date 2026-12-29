import { IpcError } from '@core/ipc/errors/ipc-error';
import { RestoreProgress, RestoreSummary } from '@backup/ipc/restore-result';

/** Where the sheet's restore is: not started, running (progress is null until the file is opened), failed or done. */
export type RestoreRun =
  | { kind: 'idle' }
  | { kind: 'running'; jobId: string; progress: RestoreProgress | null; stopping: boolean }
  | { kind: 'failed'; error: IpcError }
  | { kind: 'done'; summary: RestoreSummary };
