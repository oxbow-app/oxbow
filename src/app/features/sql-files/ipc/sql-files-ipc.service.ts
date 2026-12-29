import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { FileStamp, SqlFile } from './sql-file';

/** `.sql` files on disk, for the tabs tied to them. Every promise rejects with an `IpcError`. */
@Service()
export class SqlFilesIpcService {
  /** The file's text and the stamp it has now. */
  read(path: string): Promise<SqlFile> {
    return invokeCommand('read_sql_file', { path });
  }

  /**
   * Writes `text` to the file and resolves with its new stamp. With `expected` (Save), rejects with
   * `sqlFileChanged` when the file is no longer that version; without it (Save As), replaces any file there.
   */
  write(path: string, text: string, expected: FileStamp | null): Promise<FileStamp> {
    return invokeCommand('write_sql_file', { path, text, expected });
  }

  /** The stamp the file has now; null when it is gone. */
  stamp(path: string): Promise<FileStamp | null> {
    return invokeCommand('sql_file_stamp', { path });
  }
}
