import { QueryTree } from '@queries/models/query-tree';
import { ListMove } from '@shared/folder-list/models/list-move';

/**
 * The user's own order (`SavedQueriesIpcService.saveOrder`) after `move` in the whole tree: every id in the order
 * the rows show, a folder followed by its queries. Indexes count the siblings without the moved one, and past the
 * end is the end.
 */
export function moveInQueryTree(tree: QueryTree, move: ListMove): string[] {
  const { id } = move.placement;
  const groupId = move.kind === 'group' ? null : move.placement.groupId;
  const index = move.kind === 'group' ? move.placement.to : move.placement.index;
  const insert = (ids: readonly string[], here: boolean): string[] => {
    const others = ids.filter((other) => other !== id);
    return here ? [...others.slice(0, index), id, ...others.slice(index)] : others;
  };
  const members = new Map(
    tree.flatMap((item) =>
      item.kind === 'folder'
        ? [
            [
              item.id,
              insert(
                item.node.queries.map((query) => query.id),
                item.id === groupId,
              ),
            ] as const,
          ]
        : [],
    ),
  );
  const top = insert(
    tree.map((item) => item.id),
    groupId === null,
  );
  return top.flatMap((entry) => [entry, ...(members.get(entry) ?? [])]);
}
