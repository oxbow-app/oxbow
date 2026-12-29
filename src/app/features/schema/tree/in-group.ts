import { TableNode } from '@core/ipc/sessions/schema/schema-tree';
import { SchemaGroup } from '@schema/models/schema-group';

/** Whether a table node belongs in the section: Tables lists tables, Views every other kind. */
export const inGroup =
  (group: SchemaGroup) =>
  (table: TableNode): boolean =>
    group === 'tables' ? table.kind === 'table' : table.kind !== 'table';
