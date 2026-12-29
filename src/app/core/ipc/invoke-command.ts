import { invoke, InvokeArgs, InvokeOptions } from '@tauri-apps/api/core';
import { notifyConnectionReset } from './connection-reset-observer';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';

/**
 * `invoke` for the IPC services: resolves with the command's result as `T` (the Rust return type it
 * mirrors) and rejects with an `IpcError`, never with a raw Tauri value.
 */
export async function invokeCommand<T>(
  command: string,
  args?: InvokeArgs,
  options?: InvokeOptions,
): Promise<T> {
  try {
    return await invoke<T>(command, args, options);
  } catch (rejection) {
    const error = toIpcError(rejection);
    notifyConnectionReset(error, sessionIdOf(args));
    throw error;
  }
}

function sessionIdOf(args: InvokeArgs | undefined): string | null {
  if (args && !Array.isArray(args) && !(args instanceof ArrayBuffer) && !ArrayBuffer.isView(args)) {
    const sessionId = (args as Record<string, unknown>)['sessionId'];
    return typeof sessionId === 'string' ? sessionId : null;
  }
  return null;
}
