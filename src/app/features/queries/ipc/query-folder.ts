/** A folder of one connection's saved queries (Rust `saved_queries::QueryFolder`). One level, no subfolders. */
export type QueryFolder = {
  id: string;
  name: string;
  /** Folded in the sidebar, as the user left it. */
  collapsed: boolean;
};
