import { SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { SqlSchemaNames } from '@editor/models/sql-schema-names';

/**
 * The editor's autocomplete names from a loaded schema: every table and view by schema (columns load per
 * table, see `ColumnCatalog`). `defaultSchema` is used only when the tree has it.
 */
export function toSchemaNames(tree: SchemaTree, defaultSchema: string | null): SqlSchemaNames {
  const schemas: Record<string, readonly string[]> = {};
  for (const schema of tree.schemas) {
    schemas[schema.name] = schema.tables.map((table) => table.name);
  }
  const known = defaultSchema !== null && defaultSchema in schemas;
  return known ? { defaultSchema, schemas } : { schemas };
}
