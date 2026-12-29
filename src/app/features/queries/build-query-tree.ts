import { QueryFolder } from '@queries/ipc/query-folder';
import { SavedQuery } from '@queries/ipc/saved-query';
import { QueryTree, QueryTreeItem } from '@queries/models/query-tree';

/**
 * Puts `queries` (sorted, and filtered while searching) in their `folders` (sorted by name), and lists the folders
 * before the loose queries. A query whose folder is unknown is loose. `order` is the user's own order of folders
 * and queries, by id, or null when the section is sorted: folders and queries it does not name yet, such as new
 * ones, come first. While `filtering`, only folders with matches show, opened.
 */
export function buildQueryTree(
  folders: readonly QueryFolder[],
  queries: readonly SavedQuery[],
  order: readonly string[] | null,
  filtering: boolean,
): QueryTree {
  const ranks = new Map((order ?? []).map((id, index) => [id, index]));
  const arrange = <T extends { id: string }>(items: readonly T[]): T[] =>
    [...items].sort((a, b) => (ranks.get(a.id) ?? -1) - (ranks.get(b.id) ?? -1));
  const known = new Set(folders.map((folder) => folder.id));
  const nodes = folders
    .map((folder) => ({
      folder,
      queries: arrange(queries.filter((query) => query.folderId === folder.id)),
      expanded: filtering || !folder.collapsed,
    }))
    .filter((node) => !filtering || node.queries.length > 0)
    .map((node): QueryTreeItem => ({ kind: 'folder', id: node.folder.id, node }));
  const loose = queries
    .filter((query) => query.folderId === null || !known.has(query.folderId))
    .map((query): QueryTreeItem => ({ kind: 'query', id: query.id, query }));
  return arrange([...nodes, ...loose]);
}
