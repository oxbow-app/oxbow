import { SchemaDiagram } from '@diagram/ipc/schema-diagram';
import { ChangeMark } from '@diagram/models/change-mark';

/**
 * The loaded diagram with the pending schema changes laid over it. Dropped tables, columns, keys and indexes
 * are still in `diagram`, marked `dropped`, so they can be shown until the changes are applied.
 */
export type PendingView = {
  diagram: SchemaDiagram;
  /** By table name, as the pending changes leave it. */
  tables: ReadonlyMap<string, ChangeMark>;
  /** By table, then column name. */
  columns: ReadonlyMap<string, ReadonlyMap<string, ChangeMark>>;
  /** By `table + '\u0000' + name`, the id of the foreign key's edge. */
  foreignKeys: ReadonlyMap<string, ChangeMark>;
  /** By table, then index name. */
  indexes: ReadonlyMap<string, ReadonlyMap<string, ChangeMark>>;
  /**
   * For each table a pending change renamed: the name its card's position is saved under, the one it had
   * before the first rename.
   */
  originalNames: ReadonlyMap<string, string>;
};
