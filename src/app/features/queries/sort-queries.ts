import { SavedQuery } from '@queries/ipc/saved-query';
import { QuerySort } from '@queries/models/query-sort';

const byName = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

/**
 * `queries` in creation order, listed as `sort` asks: by name ("Query 2" before "Query 10"), else newest first. The
 * user's own order starts from newest first too; `buildQueryTree` applies it, as it orders the folders as well.
 */
export function sortQueries(
  queries: readonly SavedQuery[],
  sort: QuerySort,
): readonly SavedQuery[] {
  if (sort === 'name') {
    return [...queries].sort((a, b) => byName.compare(a.name, b.name));
  }
  return [...queries].reverse();
}
