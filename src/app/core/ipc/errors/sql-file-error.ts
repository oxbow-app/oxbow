/** A `.sql` file could not be read or written (Rust `sql_files::SqlFileError`). */
export type SqlFileError =
  | { kind: 'sqlFileMissing' }
  | { kind: 'sqlFileNotText' }
  | { kind: 'sqlFileChanged' }
  | { kind: 'sqlFileIo' };
