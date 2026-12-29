/** A saved query could not be read, written or changed (Rust `saved_queries::SavedQueryError`). */
export type SavedQueryError =
  | { kind: 'savedQueriesCorrupt' }
  | { kind: 'savedQueriesUnsupportedVersion'; version: number }
  | { kind: 'savedQueriesIo' }
  | { kind: 'savedQueryNotFound'; id: string }
  | { kind: 'emptyQueryName' }
  | { kind: 'queryFolderNotFound'; id: string }
  | { kind: 'emptyFolderName' };
