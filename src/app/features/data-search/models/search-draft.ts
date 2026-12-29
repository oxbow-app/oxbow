import { MatchMode } from '@data-search/ipc/search-request';

/** The Search Data form as the user fills it in. */
export type SearchDraft = {
  value: string;
  mode: MatchMode;
  /** The schema to search; empty for every schema. */
  schema: string;
  /** Only tables whose name contains this, ignoring case; empty for every table. */
  tables: string;
  numbers: boolean;
  uuids: boolean;
  /** Seconds one table may take, as the popup button holds it. */
  tableTimeout: string;
};
