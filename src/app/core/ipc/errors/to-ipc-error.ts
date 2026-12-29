import { BACKEND_ERROR_KINDS } from './backend-error-kinds';
import { IpcError } from './ipc-error';

/**
 * Narrows whatever an `invoke` rejected with. An object with a known `kind` is a command error from Rust
 * (its shape is checked against the Rust fixtures in tests); anything else, usually a Tauri string, becomes
 * a `transport` error.
 */
export function toIpcError(rejection: unknown): IpcError {
  if (typeof rejection === 'string') {
    return { kind: 'transport', message: rejection };
  }
  if (typeof rejection !== 'object' || rejection === null || !('kind' in rejection)) {
    return { kind: 'transport', message: String(rejection) };
  }
  const kind = rejection.kind;
  if (typeof kind !== 'string' || !Object.hasOwn(BACKEND_ERROR_KINDS, kind)) {
    return { kind: 'transport', message: JSON.stringify(rejection) };
  }
  return rejection as IpcError;
}
