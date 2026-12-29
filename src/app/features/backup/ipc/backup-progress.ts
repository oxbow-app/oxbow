/** How far a running backup is (Rust `backup::BackupProgress`). */
export type BackupProgress = {
  /** The table whose rows are being written. */
  table: string;
  /** Tables finished before it. */
  tablesDone: number;
  tableCount: number;
  /** Rows written so far, of every table. */
  rows: number;
};
