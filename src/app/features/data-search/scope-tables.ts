import { SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { SearchTable } from '@data-search/ipc/search-event';

/**
 * The tables a search covers: those of `schema` (every schema when empty) whose name contains `nameFilter`,
 * ignoring case. Views are left out: they show rows their tables already hold, and can be slow to read.
 */
export function scopeTables(tree: SchemaTree, schema: string, nameFilter: string): SearchTable[] {
  const needle = nameFilter.trim().toLowerCase();
  return tree.schemas
    .filter((node) => schema === '' || node.name === schema)
    .flatMap((node) =>
      node.tables
        .filter((table) => table.kind === 'table')
        .filter((table) => needle === '' || table.name.toLowerCase().includes(needle))
        .map((table) => ({ schema: node.name, table: table.name })),
    );
}
