import { SortKey } from '@core/ipc/common/sort-key';

/**
 * Sorts a buffered result in Rust memory (`sort_result`; an empty sort brings back the database's order) and
 * resolves with the keys it applied, leaving out any that name no column.
 */
export type ResultSorter = (sort: SortKey[]) => Promise<SortKey[]>;
