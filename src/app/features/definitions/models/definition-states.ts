import { IpcError } from '@core/ipc/errors/ipc-error';

/** Where loading a definition tab's script stands. */
export type DefinitionLoadState =
  { kind: 'loading' } | { kind: 'loaded' } | { kind: 'failed'; error: IpcError };

/** Whether a definition tab's script is being applied, or why applying it failed. */
export type DefinitionApplyState =
  { kind: 'idle' } | { kind: 'applying' } | { kind: 'failed'; error: IpcError };
