import { DriverError } from './driver-error';

/**
 * Why a backup or a restore did not finish (Rust `backup::BackupError`). For a restore, `rolledBack` says
 * nothing of it was kept; otherwise `applied` lists what ran before it stopped, one line per statement or run
 * of statements, in order.
 */
export type BackupError =
  /** The backup file or its folder could not be written; no file was left behind. */
  | { kind: 'backupWriteFailed'; message: string }
  | { kind: 'backupStopped' }
  /** The server handed back rows of `table` the backup cannot write down. */
  | { kind: 'backupUnreadableRows'; table: string }
  /** The list of backups Oxbow remembers could not be read or written. */
  | { kind: 'backupListFailed'; message: string }
  | { kind: 'restoreFileUnreadable'; message: string }
  /** The file is not UTF-8 text, so it is not a script Oxbow can run. */
  | { kind: 'restoreFileNotText' }
  | { kind: 'restoreIntoReadOnly' }
  /** The database to restore into already holds `relations` tables or views. */
  | { kind: 'restoreIntoNotEmpty'; database: string; relations: number }
  /** The connection is protected and the name typed is not the database's. */
  | { kind: 'restoreNotConfirmed'; database: string }
  /** The server rejected statement `statement` of the file (from 1); `excerpt` is how it starts. */
  | {
      kind: 'restoreFailed';
      statement: number;
      excerpt: string;
      error: DriverError;
      rolledBack: boolean;
      applied: string[];
    }
  | { kind: 'restoreStopped'; rolledBack: boolean; applied: string[] };
