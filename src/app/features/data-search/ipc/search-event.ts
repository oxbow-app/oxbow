import { DriverError } from '@core/ipc/errors/driver-error';

/** One table a search looks in (Rust `data_search::SearchTable`). */
export type SearchTable = {
  /** A PostgreSQL or SQLite schema, or a MySQL database. */
  schema: string;
  table: string;
};

/** Why a table was not searched to the end (Rust `data_search::SkipReason`). */
export type SkipReason =
  { kind: 'timedOut'; seconds: number } | { kind: 'failed'; error: DriverError };

/** How a search goes, table by table (Rust `data_search::SearchEvent`). */
export type SearchEvent =
  | { kind: 'searching'; table: SearchTable; index: number; total: number }
  | {
      kind: 'matched';
      table: SearchTable;
      /** Rows holding the value, up to the count's cap. */
      rows: number;
      /** Whether more rows than `rows` hold it. */
      more: boolean;
      /** The condition that shows those rows in the table's tab. */
      filter: string;
    }
  | { kind: 'skipped'; table: SearchTable; reason: SkipReason };
