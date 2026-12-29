import { SchemaNode, SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { BuildContext } from '@schema/models/build-context';
import { SchemaGroup } from '@schema/models/schema-group';
import { SchemaItem, TableItem, TreeNode } from '@schema/models/tree-node-base';
import { buildTableNode } from './build-table-node';
import { inGroup } from './in-group';
import { nodeId } from './node-id';

function members(schema: SchemaNode, group: SchemaGroup, context: BuildContext, depth: number) {
  return schema.tables
    .filter(inGroup(group))
    .map((member) => buildTableNode(schema.name, member, context, depth))
    .filter((item): item is TableItem => item !== undefined);
}

function schemaRow(
  schema: SchemaNode,
  group: SchemaGroup,
  context: BuildContext,
): SchemaItem | undefined {
  const children = members(schema, group, context, 1);
  if (children.length === 0) {
    return undefined;
  }
  const id = nodeId.group(schema.name, group);
  return {
    type: 'schema',
    id,
    label: schema.name,
    segments: [{ text: schema.name, match: false }],
    count: children.length,
    depth: 0,
    expandable: true,
    expanded: context.needle !== '' || context.expanded.has(id),
    children,
  };
}

/**
 * The rows of one sidebar section (Tables or Views) with filter, expansion and loaded columns applied.
 * A database with one schema lists its tables flat; with several, each schema that has members in the
 * section becomes a collapsible row holding them.
 */
export function buildTree(tree: SchemaTree, group: SchemaGroup, context: BuildContext): TreeNode[] {
  if (tree.schemas.length === 1) {
    return members(tree.schemas[0], group, context, 0);
  }
  return tree.schemas
    .map((schema) => schemaRow(schema, group, context))
    .filter((row): row is SchemaItem => row !== undefined);
}
