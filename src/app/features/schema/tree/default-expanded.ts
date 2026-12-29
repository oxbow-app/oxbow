import { SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { nodeId } from './node-id';

/**
 * What a session shows the first time. With several schemas, the first schema that has tables (or views)
 * is open in each section; a single schema is listed flat and needs nothing open.
 */
export function defaultExpanded(tree: SchemaTree): ReadonlySet<string> {
  if (tree.schemas.length < 2) {
    return new Set();
  }
  const ids = new Set<string>();
  const firstTables = tree.schemas.find((schema) => schema.tables.some((t) => t.kind === 'table'));
  const firstViews = tree.schemas.find((schema) => schema.tables.some((t) => t.kind !== 'table'));
  if (firstTables !== undefined) {
    ids.add(nodeId.group(firstTables.name, 'tables'));
  }
  if (firstViews !== undefined) {
    ids.add(nodeId.group(firstViews.name, 'views'));
  }
  return ids;
}
