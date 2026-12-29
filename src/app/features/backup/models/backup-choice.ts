/** One file the Restore sheet offers: a backup Oxbow remembers, or a file the user chose. */
export type BackupChoice = {
  path: string;
  /** The file's name, or when it was made for a remembered backup. */
  title: string;
  /** What it holds and its size, or that it was chosen by hand. */
  details: string;
};
