/** What a backup writes and where (the arguments of Rust `backup_database`). */
export type BackupRequest = {
  sessionId: string;
  /** Chosen by the caller, to stop the backup with. */
  jobId: string;
  /** The database to back up; null for the session's own. */
  database: string | null;
  /** One schema of it; null for all of it. */
  schema: string | null;
  folder: string;
  fileName: string;
  /** The local date and time, for the file's header. */
  created: string;
};

/** What a restore runs and into what (the arguments of Rust `restore_backup`). */
export type RestoreRequest = {
  sessionId: string;
  /** Chosen by the caller, to stop the restore with. */
  jobId: string;
  path: string;
  /** The database to restore into; null for the session's own. */
  database: string | null;
  /** Create `database` first instead of expecting it empty. */
  createDatabase: boolean;
  /** The database's name as the user typed it, on a protected connection. */
  confirmation: string | null;
};
