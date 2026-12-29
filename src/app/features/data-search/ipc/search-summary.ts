/** How a search ended (Rust `data_search::SearchSummary`). */
export type SearchSummary = {
  /** Tables searched to the end, with or without matches. */
  searched: number;
  matched: number;
  /** Whether Stop ended it before the last table. */
  stopped: boolean;
};
