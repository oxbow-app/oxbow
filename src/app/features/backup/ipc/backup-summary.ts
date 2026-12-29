/** An object the backup leaves out (Rust `domain::NotExported`); `reason` is a short sentence without a period. */
export type NotExported = { kind: string; name: string; reason: string };

/** What a finished backup wrote (Rust `backup::commands::BackupSummary`). */
export type BackupSummary = {
  path: string;
  sizeBytes: number;
  database: string;
  tables: number;
  rows: number;
  /** What the database holds that the file does not recreate; also listed at the end of the file. */
  notExported: NotExported[];
};
