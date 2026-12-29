import { Cell } from '@core/ipc/common/cell';
import { QuerySummary } from '@core/ipc/sessions/run/query-summary';

/** What `browse_table` returns (Rust `services::BrowseResult`); `rowsReturned` counts this page's rows. */
export type BrowseResult = QuerySummary & {
  /** A row exists after this page. */
  hasMore: boolean;
  /** The page's first row, from 0. A page read backwards that reached the start is the first one, at 0. */
  offset: number;
  pageSize: number;
  /** False when the table has no primary key: no ORDER BY, so pages may shift between requests. */
  stableOrder: boolean;
  /** The primary key columns, in table order: what a grid edit needs to find its row. */
  keyColumns: string[];
  /** Whether the grid may edit this page: only with a primary key. */
  editable: boolean;
  /** The order key of the page's first row, to read the page before it by key; null when it cannot be. */
  firstKey: Cell[] | null;
  /** The order key of the page's last row, to read the page after it by key. */
  lastKey: Cell[] | null;
};
