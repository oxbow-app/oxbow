import { QuerySummary } from '@core/ipc/sessions/run/query-summary';

/** The summary fields of a command result that carries more (a run or browse result). */
export function toSummary(result: QuerySummary): QuerySummary {
  return {
    rowsReturned: result.rowsReturned,
    rowsAffected: result.rowsAffected,
    elapsedMs: result.elapsedMs,
    timeZone: result.timeZone,
    stoppedEarly: result.stoppedEarly,
    messages: result.messages,
  };
}
