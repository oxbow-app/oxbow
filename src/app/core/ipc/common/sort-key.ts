import { SortDirection } from './sort-direction';

/** One key of a table's `ORDER BY`, by column name (Rust `domain::SortKey`). */
export type SortKey = { column: string; direction: SortDirection };
