import { IpcError } from '@core/ipc/errors/ipc-error';

/** The state of the sheet's Test button. Any edit to the form resets it to `idle`. */
export type ConnectionCheck =
  | { status: 'idle' }
  | { status: 'testing' }
  | { status: 'succeeded' }
  | { status: 'failed'; error: IpcError };
