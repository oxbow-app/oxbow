import { TableRef } from '@core/ipc/common/table-ref';
import { TableView } from '@core/ipc/sessions/browse/table-view';
import { QueryRun } from '@core/ipc/sessions/run/query-run';

/** Where a result came from: an editor statement (its SQL) or a browsed table with its tab's view. */
export type ExportOrigin =
  | { kind: 'query'; sql: string }
  | { kind: 'table'; table: TableRef; view: TableView };

/** The result an Export menu exports: its run, the session it ran on, and where it came from. */
export type ExportTarget = {
  run: QueryRun;
  /** Null once the window disconnected: nothing can be exported then. */
  sessionId: string | null;
  origin: ExportOrigin;
};
