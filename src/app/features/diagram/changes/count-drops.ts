import { SchemaChange } from '@diagram/ipc/schema-change';
import { DropSummary } from '@diagram/models/drop-summary';

/** How many tables and columns `changes` drop. */
export function countDrops(changes: readonly SchemaChange[]): DropSummary {
  return {
    tables: changes.filter((change) => change.kind === 'dropTable').length,
    columns: changes.filter((change) => change.kind === 'dropColumn').length,
  };
}
