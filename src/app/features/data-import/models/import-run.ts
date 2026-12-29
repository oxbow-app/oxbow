import { ImportSummary } from '@data-import/ipc/import-summary';
import { IpcError } from '@core/ipc/errors/ipc-error';

/** Where the sheet's import is: not started, inserting, failed (nothing kept) or done. */
export type ImportRun =
  | { kind: 'idle' }
  | { kind: 'importing'; rows: number; stopping: boolean }
  | { kind: 'failed'; error: IpcError }
  | { kind: 'done'; summary: ImportSummary; table: string };
