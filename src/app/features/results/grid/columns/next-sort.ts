import { SortKey } from '@core/ipc/common/sort-key';

/**
 * The sort after a click on `column`'s sort button, which cycles ascending → descending → unsorted. A plain
 * click sorts by that column alone; with `additive` (Shift) the column is added as the least significant key,
 * or changed in place when it is already a key.
 */
export function nextSort(sort: readonly SortKey[], column: string, additive: boolean): SortKey[] {
  const current = sort.find((key) => key.column === column);
  const next: SortKey | null =
    current === undefined
      ? { column, direction: 'asc' }
      : current.direction === 'asc'
        ? { column, direction: 'desc' }
        : null;
  if (!additive) {
    return next === null ? [] : [next];
  }
  if (next === null) {
    return sort.filter((key) => key.column !== column);
  }
  if (current === undefined) {
    return [...sort, next];
  }
  return sort.map((key) => (key.column === column ? next : key));
}
