import { ColumnMeta } from '@core/ipc/common/column-meta';

/**
 * Loads (and caches) the columns of one table for the autocomplete. Rejects when they cannot be read; the
 * editor then simply offers nothing for that table.
 */
export type SqlColumnLoader = (schema: string, table: string) => Promise<readonly ColumnMeta[]>;
