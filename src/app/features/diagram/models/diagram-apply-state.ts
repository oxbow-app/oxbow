import { IpcError } from '@core/ipc/errors/ipc-error';

/** Where applying the pending schema changes is: not asked, running, or failed with the reason. */
export type DiagramApplyState =
  { kind: 'idle' } | { kind: 'applying' } | { kind: 'failed'; error: IpcError };
