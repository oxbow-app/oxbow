/** What `fetch_more` read (Rust `sessions::FetchMoreResult`). */
export type FetchMoreResult = {
  /** Rows the result holds now, the earlier ones included. */
  rowsBuffered: number;
  /** More rows exist than were buffered. */
  truncated: boolean;
  /** The statement paused again with more rows to give. */
  canFetchMore: boolean;
  /** It paused because buffered results reached their shared memory budget: nothing more is read until other results are freed. */
  atMemoryLimit: boolean;
};
