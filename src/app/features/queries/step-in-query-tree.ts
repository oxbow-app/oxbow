import { QueryTree } from '@queries/models/query-tree';
import { ListMove } from '@shared/folder-list/models/list-move';

/**
 * The move of ⌃⇧↑/↓ and of Move Up and Move Down: folder or query `id` goes one place up (`step` -1) or down (1)
 * among its siblings, the top-level items or the queries of its folder. Null at either end.
 */
export function stepInQueryTree(tree: QueryTree, id: string, step: -1 | 1): ListMove | null {
  const item = tree.find((candidate) => candidate.id === id);
  const folder = tree.flatMap((candidate) =>
    candidate.kind === 'folder' && candidate.node.queries.some((query) => query.id === id)
      ? [candidate.node]
      : [],
  )[0];
  const siblings: readonly { id: string }[] = item === undefined ? (folder?.queries ?? []) : tree;
  const from = siblings.findIndex((sibling) => sibling.id === id);
  const to = from + step;
  if (from === -1 || to < 0 || to >= siblings.length) {
    return null;
  }
  if (item?.kind === 'folder') {
    return { kind: 'group', placement: { id, to } };
  }
  const groupId = item === undefined ? (folder?.folder.id ?? null) : null;
  return { kind: 'item', placement: { id, groupId, index: to } };
}
