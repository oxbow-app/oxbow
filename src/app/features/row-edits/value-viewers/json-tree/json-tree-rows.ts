import { jsonPath } from '@row-edits/value-viewers/json-tree/json-path';
import { JsonNode, JsonStep } from '@row-edits/value-viewers/json-tree/models/json-node';
import { JsonTreeRow } from '@row-edits/value-viewers/json-tree/models/json-tree-row';

/** Levels open when the tree first shows: the root and its members. */
const OPEN_DEPTH = 1;

/** What decides which rows show and which are open. */
export type JsonTreeView = {
  /** Nodes the user opened or closed, by id, over the default (the first levels open). */
  expanded: ReadonlyMap<string, boolean>;
  /** Search text: only matching nodes and the nodes above them show, all open. Empty shows every node. */
  query: string;
};

/** The rows of a JSON tree from its root, or `null` when a search matches nothing. */
export function jsonTreeRows(root: JsonNode, view: JsonTreeView): JsonTreeRow | null {
  return rowFor(root, [], '$', view.query.trim().toLowerCase(), view.expanded);
}

function rowFor(
  node: JsonNode,
  steps: readonly JsonStep[],
  label: string,
  query: string,
  expanded: ReadonlyMap<string, boolean>,
): JsonTreeRow | null {
  const id = jsonPath(steps);
  const match = query !== '' && matches(label, node, query);
  // Below a match every node shows: the match is what the user looks for.
  const childQuery = match ? '' : query;
  const children = childrenOf(node)
    .map(([step, child]) => rowFor(child, [...steps, step], labelOf(step), childQuery, expanded))
    .filter((row) => row !== null);
  if (query !== '' && !match && children.length === 0) {
    return null;
  }
  const expandable = node.kind === 'object' || node.kind === 'array';
  return {
    id,
    depth: steps.length,
    label,
    preview: previewOf(node),
    kind: node.kind,
    expandable: expandable && children.length > 0,
    expanded: query !== '' || (expanded.get(id) ?? steps.length <= OPEN_DEPTH),
    match,
    children,
  };
}

function childrenOf(node: JsonNode): [JsonStep, JsonNode][] {
  if (node.kind === 'object') {
    return node.entries.map(({ key, node: child }) => [key, child]);
  }
  if (node.kind === 'array') {
    return node.items.map((child, index) => [index, child]);
  }
  return [];
}

function previewOf(node: JsonNode): string {
  switch (node.kind) {
    case 'object':
      return `{${node.entries.length}}`;
    case 'array':
      return `[${node.items.length}]`;
    default:
      return node.text;
  }
}

function labelOf(step: JsonStep): string {
  return typeof step === 'number' ? `[${step}]` : step;
}

/** Whether the key, or a value that is not a container, holds the search text. */
function matches(label: string, node: JsonNode, query: string): boolean {
  if (label.toLowerCase().includes(query)) {
    return true;
  }
  switch (node.kind) {
    case 'object':
    case 'array':
      return false;
    case 'string':
      return node.value.toLowerCase().includes(query);
    default:
      return node.text.toLowerCase().includes(query);
  }
}
