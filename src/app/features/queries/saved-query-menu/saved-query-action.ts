/** What a saved query's "…" menu can do, besides moving it to a folder (`SavedQueryMenuComponent.moved`). */
export type SavedQueryAction =
  'rename' | 'duplicate' | 'copy-sql' | 'move-to-new-folder' | 'move-up' | 'move-down' | 'delete';
