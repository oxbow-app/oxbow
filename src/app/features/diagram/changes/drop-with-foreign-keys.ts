import { SchemaChange } from '@diagram/ipc/schema-change';
import { ForeignKey } from '@structure/ipc/table-structure';
import { foreignKeyId } from '@diagram/changes/foreign-key-id';
import { DropRequest } from '@diagram/models/drop-request';
import { PendingView } from '@diagram/models/pending-view';

/**
 * Dropping `table` (or its `column`) as pending changes. The foreign keys that use it, from another table or
 * (for a column) from its own, would make the engine refuse the drop, so they are dropped first; that drops
 * the link between the tables, never their rows. With such keys the result is a question to ask before; without,
 * the changes alone.
 */
export function dropWithForeignKeys(
  view: PendingView,
  table: string,
  column?: string,
): DropRequest | SchemaChange[] {
  const schema = view.diagram.schema;
  const keys = view.diagram.foreignKeys.filter(
    (key) =>
      view.foreignKeys.get(foreignKeyId(key.table, key.name)) !== 'dropped' &&
      uses(key, schema, table, column),
  );
  const drop: SchemaChange =
    column === undefined ? { kind: 'dropTable', table } : { kind: 'dropColumn', table, column };
  const changes: SchemaChange[] = [
    ...keys.map((key): SchemaChange => ({
      kind: 'dropForeignKey',
      table: key.table,
      name: key.name,
    })),
    drop,
  ];
  if (keys.length === 0) {
    return changes;
  }
  const what = column === undefined ? `table “${table}”` : `column “${table}.${column}”`;
  const listed = keys.map(describe).join(', ');
  const these =
    keys.length === 1 ? 'This foreign key uses it' : `These ${keys.length} foreign keys use it`;
  return {
    heading: `Drop ${what}?`,
    message:
      `${these}: ${listed}. ${keys.length === 1 ? 'It is' : 'They are'} dropped too, so the tables are no longer ` +
      'linked; the rows in the other tables stay. Nothing changes in the database until you apply.',
    confirmLabel: column === undefined ? 'Drop Table' : 'Drop Column',
    changes,
  };
}

/** Whether `key` stops working without the table (or column): it points at it, or is built on the column. */
function uses(key: ForeignKey, schema: string, table: string, column: string | undefined): boolean {
  const pointsAt = key.referencedSchema === schema && key.referencedTable === table;
  if (column === undefined) {
    // The table's own keys go with it.
    return pointsAt && key.table !== table;
  }
  return (
    (pointsAt && key.referencedColumns.includes(column)) ||
    (key.table === table && key.columns.includes(column))
  );
}

/** `orders.user_id → users.id`. */
function describe(key: ForeignKey): string {
  const from = key.columns.map((name) => `${key.table}.${name}`).join(', ');
  const to = key.referencedColumns.map((name) => `${key.referencedTable}.${name}`).join(', ');
  return `${from} → ${to}`;
}
