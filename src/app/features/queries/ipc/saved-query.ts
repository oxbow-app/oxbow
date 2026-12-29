/** A named SQL script saved for one connection (Rust `domain::SavedQuery`). */
export type SavedQuery = {
  id: string;
  /** The saved connection it belongs to. */
  connectionId: string;
  name: string;
  sql: string;
  /** Last save or rename: milliseconds since the Unix epoch. */
  updatedAtMs: number;
  /** The connection's folder it sits in, or null when it is loose. */
  folderId: string | null;
};
