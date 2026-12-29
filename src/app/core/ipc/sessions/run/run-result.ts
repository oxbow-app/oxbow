import { ColumnSource } from './column-source';
import { EditTarget } from './edit-target';
import { QuerySummary } from './query-summary';

/**
 * What `run_statement` returns (Rust `services::RunResult`): the summary plus the buffered result's handle.
 * `rowsReturned` counts the buffered rows.
 */
export type RunResult = QuerySummary & {
  /** Pages of this result come from `fetch_page`; free it with `release_result`. */
  resultId: string;
  rowsBuffered: number;
  /** More rows exist than were buffered. */
  truncated: boolean;
  /** The statement is paused at the cap with more rows to give: `fetch_more` reads on. */
  canFetchMore: boolean;
  /** It paused because buffered results reached their shared memory budget, not at the row cap. */
  atMemoryLimit: boolean;
  pageSize: number;
  /** The statement changes the schema (`CREATE`, `ALTER`, `DROP`...). */
  changesSchema: boolean;
  /** The table the grid may edit this result in; null keeps it read-only. */
  editTarget: EditTarget | null;
  /** The table column each result column reads, in result order; null for a computed value. */
  columnSources: (ColumnSource | null)[];
};
