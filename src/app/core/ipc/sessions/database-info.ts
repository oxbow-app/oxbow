/** One database of the server (Rust `domain::DatabaseInfo`). */
export type DatabaseInfo = {
  name: string;
  /** A maintenance database the engine ships with; listed after the others. */
  isSystem: boolean;
  /** The database the session is connected to. */
  isCurrent: boolean;
};
