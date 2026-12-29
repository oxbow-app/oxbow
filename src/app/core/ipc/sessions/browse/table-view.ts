import { SortKey } from '@core/ipc/common/sort-key';

/**
 * How a table tab shows its table (Rust `domain::TableView`): sort keys, most significant first (the primary
 * key breaks ties), and a free-text SQL condition placed inside `WHERE (...)`; null or blank means no filter.
 */
export type TableView = { sort: SortKey[]; filter: string | null };
