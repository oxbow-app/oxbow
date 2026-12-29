import { QueryFolder } from '@queries/ipc/query-folder';
import { SavedQuery } from '@queries/ipc/saved-query';

/** A folder as the Queries section shows it. */
export type QueryFolderNode = {
  folder: QueryFolder;
  /** Its queries, in the section's order (only the matching ones while searching). */
  queries: readonly SavedQuery[];
  /** Shown open: unfolded by the user, or holding matches of the search. */
  expanded: boolean;
};

/** A top-level item of the Queries section: a folder, or a loose query. */
export type QueryTreeItem =
  | { kind: 'folder'; id: string; node: QueryFolderNode }
  | { kind: 'query'; id: string; query: SavedQuery };

/** The Queries section: its top-level items in order. */
export type QueryTree = readonly QueryTreeItem[];
