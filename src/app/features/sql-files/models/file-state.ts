import { FileStamp } from '@sql-files/ipc/sql-file';

/**
 * What Oxbow knows about the file of one tab. `savedText` is the text the file holds as last read or written
 * here (null while it is being read), so the tab is edited when its script differs from it.
 */
export type FileState = {
  path: string;
  savedText: string | null;
  stamp: FileStamp | null;
  /** Another program changed the file, or removed it, while the tab had edits; the tab shows a notice. */
  conflict: FileConflict | null;
  /** Why the last read or save failed, in a line; null when it worked. */
  error: string | null;
};

/** How the file on disk differs from what the tab was read from. */
export type FileConflict = 'changed' | 'deleted';
