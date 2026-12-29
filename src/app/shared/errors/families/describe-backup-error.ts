import { ErrorDescription } from '@shared/errors/error-description';
import { describeDriverError } from '@shared/errors/families/describe-driver-error';
import { BackupError } from '@core/ipc/errors/backup-error';

/** The message for a `BackupError`, one case per kind. */
export function describeBackupError(error: BackupError): ErrorDescription {
  switch (error.kind) {
    case 'backupWriteFailed':
      return {
        title:
          'Oxbow couldn’t write the backup. Check the folder, its permissions and the free space. No file was left behind.',
        detail: error.message,
      };
    case 'backupStopped':
      return { title: 'The backup was stopped. No file was left behind.', detail: null };
    case 'backupUnreadableRows':
      return {
        title: `Oxbow couldn’t read the rows of ${error.table} as text, so the backup was not written.`,
        detail: null,
      };
    case 'backupListFailed':
      return {
        title: 'Oxbow couldn’t read its list of backups. Choose the backup file instead.',
        detail: error.message,
      };
    case 'restoreFileUnreadable':
      return {
        title:
          'Oxbow couldn’t read the file. Check that it’s still there and that it’s an .sql or .sql.gz file.',
        detail: error.message,
      };
    case 'restoreFileNotText':
      return {
        title:
          'The file isn’t UTF-8 text, so Oxbow can’t run it. A dump with raw binary values needs the tool that made it.',
        detail: null,
      };
    case 'restoreIntoReadOnly':
      return {
        title: 'This connection is Read Only, and a restore changes the database.',
        detail: 'Turn off Read Only in the connection’s settings to restore into it.',
      };
    case 'restoreIntoNotEmpty':
      return {
        title: `${error.database} isn’t empty: it has ${countOf(error.relations, 'table or view', 'tables and views')}. Restore into a new database, or empty this one first.`,
        detail: null,
      };
    case 'restoreNotConfirmed':
      return {
        title: `Type ${error.database} to confirm the restore into this protected connection.`,
        detail: null,
      };
    case 'restoreFailed':
      return {
        title: `The server rejected statement ${error.statement.toLocaleString('en-US')} of the file (${error.excerpt}). ${restoreAftermath(error.rolledBack)}`,
        detail: describeDriverError(error.error).detail,
      };
    case 'restoreStopped':
      return {
        title: `The restore was stopped. ${restoreAftermath(error.rolledBack)}`,
        detail: null,
      };
  }
}

/** What a restore that did not finish left in the database. */
function restoreAftermath(rolledBack: boolean): string {
  return rolledBack
    ? 'Nothing was restored: the database is as it was.'
    : 'This engine can’t undo a restore, so what ran before it stays in the database.';
}

/** `1 table or view`, `12 tables and views`. */
function countOf(count: number, one: string, many: string): string {
  return `${count.toLocaleString('en-US')} ${count === 1 ? one : many}`;
}
