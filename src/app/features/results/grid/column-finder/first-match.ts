import { ColumnMeta } from '@core/ipc/common/column-meta';

/**
 * Where the finder lands as the query changes: the first match whose name starts with it, since that is usually
 * the column being typed, or else the first match.
 */
export function firstMatch(
  columns: readonly ColumnMeta[],
  matches: readonly number[],
  query: string,
): number {
  const needle = query.trim().toLowerCase();
  const starting = matches.findIndex((col) => columns[col].name.toLowerCase().startsWith(needle));
  return Math.max(starting, 0);
}
