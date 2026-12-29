import { IpcError } from '@core/ipc/errors/ipc-error';

/** Where a table tab's exact row count stands. */
export type RowCountState =
  | { status: 'idle' }
  /** `previous` is the count being refreshed, shown meanwhile; null on a first count. */
  | { status: 'counting'; countId: string; previous: number | null }
  | { status: 'counted'; rows: number }
  | { status: 'failed'; error: IpcError };
