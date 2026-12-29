import { AvailableUpdate } from '@updates/ipc/available-update';
import { ErrorDescription } from '@shared/errors/error-description';

/**
 * Where the update notice is. `idle` shows nothing; `upToDate` and `checking` only follow a check from the menu.
 * `failed` keeps the update it was working on (null when the check itself failed), so Try Again picks up there.
 */
export type UpdateState =
  | { kind: 'idle' }
  | { kind: 'checking' }
  | { kind: 'upToDate' }
  | { kind: 'available'; update: AvailableUpdate }
  /** `fraction` from 0 to 1, or null when the server did not say how big the package is. */
  | { kind: 'downloading'; update: AvailableUpdate; fraction: number | null }
  /** Downloaded and verified, waiting for the user to leave the workspace (unsaved edits were not discarded). */
  | { kind: 'ready'; update: AvailableUpdate }
  | { kind: 'installing'; update: AvailableUpdate }
  | { kind: 'failed'; update: AvailableUpdate | null; error: ErrorDescription };
