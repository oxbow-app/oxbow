import { ColumnMeta } from '@core/ipc/common/column-meta';
import { SortKey } from '@core/ipc/common/sort-key';
import { ColumnSortState } from '@results/grid/columns/models/column-sort-state';

/** The sort state of each column, by position; ranks only show when more than one key sorts. */
export function columnSortStates(
  columns: readonly ColumnMeta[],
  sort: readonly SortKey[],
): ColumnSortState[] {
  return columns.map((column) => {
    const index = sort.findIndex((key) => key.column === column.name);
    if (index === -1) {
      return null;
    }
    return { direction: sort[index].direction, rank: sort.length > 1 ? index + 1 : null };
  });
}
