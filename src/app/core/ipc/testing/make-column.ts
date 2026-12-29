import { ColumnMeta } from '@core/ipc/common/column-meta';

/** A column for tests: name and type, not a key and nullable unless said otherwise. */
export function makeColumn(
  name: string,
  typeName = 'text',
  extra: Partial<ColumnMeta> = {},
): ColumnMeta {
  return { name, typeName, nullable: true, isPrimaryKey: false, ...extra };
}
