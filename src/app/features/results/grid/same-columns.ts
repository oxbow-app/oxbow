import { ColumnMeta } from '@core/ipc/common/column-meta';

/** Whether two results have the same columns, by name and type, in the same order. */
export function sameColumns(a: readonly ColumnMeta[], b: readonly ColumnMeta[]): boolean {
  return (
    a.length === b.length &&
    a.every((column, i) => column.name === b[i].name && column.typeName === b[i].typeName)
  );
}
