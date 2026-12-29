import { IpcError } from '@core/ipc/errors/ipc-error';

/** Where loading a diagram is: not asked yet, reading the catalog, shown, or failed with the reason. */
export type DiagramLoadState =
  { kind: 'idle' } | { kind: 'loading' } | { kind: 'loaded' } | { kind: 'failed'; error: IpcError };
