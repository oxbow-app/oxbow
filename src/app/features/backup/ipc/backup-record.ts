/** A backup Oxbow made and still finds on disk (Rust `backup::BackupRecord`). */
export type BackupRecord = {
  connectionId: string;
  path: string;
  database: string;
  /** The one schema it covers, or null for the whole database. */
  schema: string | null;
  /** When it was made, in milliseconds since the Unix epoch. */
  createdAtMs: number;
  sizeBytes: number;
};
