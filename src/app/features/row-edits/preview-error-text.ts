import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { describeIpcError } from '@shared/errors/describe-ipc-error';

/**
 * What to show when the SQL of pending edits could not be built. A resource wraps a rejection that is not an
 * `Error` (every `IpcError`) and keeps it as `cause`.
 */
export function previewErrorText(failure: unknown): string {
  const rejection = failure instanceof Error && failure.cause !== undefined ? failure.cause : failure;
  return describeIpcError(toIpcError(rejection)).title;
}
