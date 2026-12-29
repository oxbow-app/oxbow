import { Row } from '@core/ipc/common/row';

/** How a run loads and frees its other pages; the run itself never knows which command is behind it. */
export type PageLoader = {
  /** True when the result is fully buffered, so its page count is exact and moving never touches the database. */
  readonly buffered: boolean;
  /**
   * Loads the page at `offset`. `totalRows` is the exact row count when the caller has one: a table browse
   * then reads its last page from the end of the order instead of by OFFSET.
   */
  load(offset: number, pageSize: number, totalRows?: number): Promise<LoadedPage>;
  /** Frees what the backend holds for the result. Safe to call more than once. */
  release(): Promise<void>;
};

/** One page a `PageLoader` delivered. */
export type LoadedPage = {
  rows: Row[];
  /** Where the page starts: the offset asked for, unless a table page moved to the first page. */
  offset: number;
  /** A row exists after this page. */
  hasMore: boolean;
};
