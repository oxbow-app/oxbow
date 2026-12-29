import { IpcError } from '@core/ipc/errors/ipc-error';
import { BackupProgress } from '@backup/ipc/backup-progress';
import { BackupSummary } from '@backup/ipc/backup-summary';

/** Where the sheet's backup is: not started, writing (progress is null until the first table), failed or done. */
export type BackupRun =
  | { kind: 'idle' }
  | { kind: 'running'; jobId: string; progress: BackupProgress | null; stopping: boolean }
  | { kind: 'failed'; error: IpcError }
  | { kind: 'done'; summary: BackupSummary };
