import { ImportTarget } from '@data-import/ipc/import-target';
import { ImportTargetDraft } from './models/import-target-draft';

/**
 * The target to send, or null while the draft cannot be imported: no table, no name, no column, or a new
 * column without a name or a type.
 */
export function buildImportTarget(draft: ImportTargetDraft): ImportTarget | null {
  if (draft.destination === 'existing') {
    const columns = [...draft.mapping].flatMap(([source, target]) =>
      target === null ? [] : [{ source, target }],
    );
    if (draft.table === null || columns.length === 0) {
      return null;
    }
    return { kind: 'existingTable', schema: draft.schema, table: draft.table, columns };
  }

  const table = draft.newTableName.trim();
  const included = draft.newColumns.filter((column) => column.included);
  const columns = included.map((column) => ({
    source: column.source,
    name: column.name.trim(),
    dataType: column.dataType.trim(),
  }));
  const incomplete = columns.some((column) => column.name === '' || column.dataType === '');
  if (table === '' || columns.length === 0 || incomplete) {
    return null;
  }
  const key = columns.find((column) => column.source === draft.primaryKey);
  return {
    kind: 'newTable',
    schema: draft.schema,
    table,
    columns,
    primaryKey: key === undefined ? [] : [key.name],
  };
}
