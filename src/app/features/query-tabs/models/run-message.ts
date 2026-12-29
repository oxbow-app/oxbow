import { ServerMessage } from '@core/ipc/sessions/run/query-summary';
import { ErrorDescription } from '@shared/errors/error-description';

/** One line of a query tab's Messages tab. */
export type RunMessage = RunMessageBody & { id: number };

/** What a Messages line says: how a statement ended, or why the run could not start. */
export type RunMessageBody =
  | {
      kind: 'succeeded';
      label: string;
      text: string;
      elapsedMs: number;
      serverMessages: readonly ServerMessage[];
    }
  | { kind: 'failed'; label: string; error: ErrorDescription }
  | { kind: 'cancelled'; label: string };
