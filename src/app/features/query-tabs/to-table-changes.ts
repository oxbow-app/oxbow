import { ColumnMeta } from '@core/ipc/common/column-meta';
import { EditTarget } from '@core/ipc/sessions/run/edit-target';
import { ColumnValue, PendingChange } from '@row-edits/ipc/pending-change';

/**
 * The grid's edits to an editor result, with each result column named as its table column, so an alias
 * (`name AS label`) writes to `name`.
 */
export function toTableChanges(
  changes: readonly PendingChange[],
  columns: readonly ColumnMeta[],
  target: EditTarget,
): PendingChange[] {
  const tableColumn = new Map(columns.map((column, index) => [column.name, target.columns[index]]));
  const rename = (column: string): string => tableColumn.get(column) ?? column;
  const renameValue = ([column, value]: ColumnValue): ColumnValue => [rename(column), value];
  return changes.map((change): PendingChange => {
    switch (change.kind) {
      case 'update':
        return {
          kind: 'update',
          key: change.key.map(renameValue),
          set: change.set.map(renameValue),
          defaults: change.defaults.map(rename),
        };
      case 'insert':
        return { kind: 'insert', values: change.values.map(renameValue) };
      case 'delete':
        return { kind: 'delete', key: change.key.map(renameValue) };
    }
  });
}
