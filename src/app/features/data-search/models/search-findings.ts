import { SearchTable, SkipReason } from '@data-search/ipc/search-event';

/** A table holding the value: how many rows, and the filter that shows them. */
export type SearchMatch = {
  table: SearchTable;
  rows: number;
  more: boolean;
  filter: string;
};

/** A table the search had to leave out, and why. */
export type SearchSkip = {
  table: SearchTable;
  reason: SkipReason;
};

/** Where the search is in its list of tables. */
export type SearchProgress = {
  table: SearchTable;
  index: number;
  total: number;
};
