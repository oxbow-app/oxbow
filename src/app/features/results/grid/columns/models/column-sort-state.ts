import { SortDirection } from '@core/ipc/common/sort-direction';

/** How a column header shows the sort: its direction and, when several keys sort, its rank from 1. */
export type ColumnSortState = { direction: SortDirection; rank: number | null } | null;
