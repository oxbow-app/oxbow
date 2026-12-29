import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { RowEditsIpcService } from '@row-edits/ipc/row-edits-ipc.service';
import { TableRowCounterContext } from '@table-tabs/models/table-row-counter-context';

/** What a table session needs from the workspace; `TableSessions` passes it in. */
export type TableSessionContext = {
  ipc: Pick<SessionsIpcService, 'browseTable'>;
  /** Saving and previewing the grid's pending edits. */
  edits: Pick<RowEditsIpcService, 'applyEdits' | 'previewEdits'>;
  /** Counting the table's rows. */
  rowsIpc: TableRowCounterContext['ipc'];
  /** Rows on a table's first page (Settings > General). */
  pageSize(): number;
  /** The backend session to browse on; null once the window disconnected. */
  sessionId(): string | null;
  /** Receives `QuerySummary.timeZone` after each page query. */
  updateTimeZone(timeZone: string | null): void;
  /** A filter ran without error: the table's filter history keeps it. */
  rememberFilter(filter: string): void;
  /** A new id for each row count, unique across windows. */
  newCountId(): string;
};
