import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { PlanIpcService } from '@query-plan/ipc/plan-ipc.service';
import { RowEditsIpcService } from '@row-edits/ipc/row-edits-ipc.service';

/** What a query session needs from the workspace; `QuerySessions` passes it in. */
export type QuerySessionContext = {
  ipc: Pick<SessionsIpcService, 'runStatement' | 'cancel'>;
  /** Saving and previewing the grid's pending edits. */
  edits: Pick<RowEditsIpcService, 'applyEdits' | 'previewEdits'>;
  plans: Pick<PlanIpcService, 'explain'>;
  /** Rows on a result's first page (Settings > General). */
  pageSize(): number;
  /** The backend session to run on; null once the window disconnected. */
  sessionId(): string | null;
  /** The schema a table named without one is in, for a plan to look its tables up; null when unknown. */
  defaultSchema(): string | null;
  /** Receives `QuerySummary.timeZone` after each statement. */
  updateTimeZone(timeZone: string | null): void;
  /** A statement changed the schema, so what shows the structure must load it again. */
  schemaChanged(): void;
  /** The query parameters the statements use, each once, in order (`SqlIpcService.statementParameters`). */
  parameterNames(statements: readonly string[]): Promise<string[]>;
};
