import { ErrorDescription } from '@shared/errors/error-description';

/** What the Export menu is doing, shown in its status line. */
export type ExportStatus =
  | { kind: 'idle' }
  | { kind: 'copying' }
  | { kind: 'copied' }
  /** `cancellable` for a re-run, which Cancel stops on the server. */
  | { kind: 'saving'; rowsWritten: number; cancellable: boolean }
  | { kind: 'saved'; rowsWritten: number }
  | { kind: 'cancelled' }
  | { kind: 'failed'; error: ErrorDescription };
