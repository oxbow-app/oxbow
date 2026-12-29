import { ColumnMeta } from '@core/ipc/common/column-meta';
import { Row } from '@core/ipc/common/row';
import { PageLoader } from '@core/ipc/sessions/browse/page-loader';
import { ColumnSource } from './column-source';
import { EditTarget } from './edit-target';
import { MoreFetcher } from './more-fetcher';
import { ResultSorter } from './result-sorter';
import { QuerySummary } from './query-summary';

/** Starts a statement, delivering every channel event to `onEvent`, and resolves once it ended. */
export type QueryRunStart = (onEvent: (event: QueryEvent) => void) => Promise<StartedRun>;

/**
 * One message on a running statement's channel (Rust `commands::QueryEvent`): the columns once, then the
 * first page of rows, then (editor queries only) how many rows are buffered while the rest arrives.
 */
export type QueryEvent =
  | { kind: 'columns'; columns: ColumnMeta[] }
  | { kind: 'rows'; rows: Row[] }
  | { kind: 'progress'; bufferedRows: number };

/** What starting a run resolves with: its summary, where the first page sits, and how to reach the rest. */
export type StartedRun = {
  summary: QuerySummary;
  /** Rows per page the backend used for the first page. */
  pageSize: number;
  /** Row offset of the first page. */
  offset: number;
  /** Rows kept by the backend; null for a table browse, which does not buffer. */
  rowsBuffered: number | null;
  /** More rows exist than were buffered. */
  truncated: boolean;
  /** The statement paused at the memory budget shared by buffered results, not at the row cap. */
  atMemoryLimit: boolean;
  /** Reads on from the paused statement; null when it cannot (it ended, or a table browse). */
  fetchMore: MoreFetcher | null;
  /** Sorts the buffered rows in memory; null for a table browse, which the database sorts. */
  sorter: ResultSorter | null;
  /** A row exists after the first page. */
  hasMore: boolean;
  /** False for a table without a primary key; null when the question does not apply (editor queries). */
  stableOrder: boolean | null;
  /** Primary key columns of a browsed table; empty for editor queries. */
  keyColumns: string[];
  /** Whether the grid may edit the rows: a browsed table with a primary key, or an editor result with an `editTarget`. */
  editable: boolean;
  /** Where an editor result's edits go; null for a table browse and a read-only result. */
  editTarget: EditTarget | null;
  /** The table column each result column reads, for following foreign keys; empty for a table browse. */
  columnSources: (ColumnSource | null)[];
  /** The buffered result's id (exports read it); null for a table browse. */
  resultId: string | null;
  /** The statement changed the schema (DDL); false for a table browse. */
  changesSchema: boolean;
  loader: PageLoader;
};
