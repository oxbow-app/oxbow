import { SearchTable } from './search-event';

/** Whether a value must be the column's whole value, or only part of it (ignoring case). */
export type MatchMode = 'exact' | 'contains';

/** A search over `tables` (Rust `data_search::SearchRequest`). */
export type SearchRequest = {
  value: string;
  mode: MatchMode;
  /** Also number columns. */
  numbers: boolean;
  /** Also columns of a UUID type. */
  uuids: boolean;
  tables: SearchTable[];
  /** The longest one table may take before it is skipped. */
  tableTimeoutSeconds: number;
};
