import { QuerySort } from '@queries/models/query-sort';

const SORT_KEY = 'oxbow.querySort';

function readAll(): Record<string, QuerySort> {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(SORT_KEY) ?? 'null');
    return typeof parsed === 'object' && parsed !== null
      ? (parsed as Record<string, QuerySort>)
      : {};
  } catch {
    return {};
  }
}

/** The sort chosen for `connectionId`'s queries on this machine; the user's own order by default. */
export function readQuerySort(connectionId: string | null): QuerySort {
  const sort = connectionId === null ? undefined : readAll()[connectionId];
  return sort === 'name' || sort === 'newest' ? sort : 'manual';
}

/** Remembers the sort for `connectionId`. Storage is a convenience: without it the choice lasts this session. */
export function writeQuerySort(connectionId: string, sort: QuerySort): void {
  try {
    localStorage.setItem(SORT_KEY, JSON.stringify({ ...readAll(), [connectionId]: sort }));
  } catch {
    // Without storage the sort resets on the next launch.
  }
}
