/** What tells one version of a file from another (Rust `sql_files::FileStamp`). */
export type FileStamp = {
  /** Milliseconds since the Unix epoch; 0 when the file system keeps no time. */
  modifiedMs: number;
  size: number;
};

/** A `.sql` file as read: its text and the stamp it had (Rust `sql_files::SqlFile`). */
export type SqlFile = {
  text: string;
  stamp: FileStamp;
};
