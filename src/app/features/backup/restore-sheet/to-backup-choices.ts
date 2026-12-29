import { BackupRecord } from '@backup/ipc/backup-record';
import { formatFileSize } from '@backup/format-file-size';
import { BackupChoice } from '@backup/models/backup-choice';
import { fileName } from '@shared/files/file-name';

/**
 * What the Restore list shows: the files the user chose (newest first), then the remembered backups, each
 * by date with what it holds and its size. A chosen file that is also remembered shows once, as remembered.
 */
export function toBackupChoices(
  records: readonly BackupRecord[],
  picked: readonly string[],
): BackupChoice[] {
  const remembered = records.map((record): BackupChoice => ({
    path: record.path,
    title: new Date(record.createdAtMs).toLocaleString('en-US', {
      dateStyle: 'medium',
      timeStyle: 'short',
    }),
    details: [record.database, record.schema, formatFileSize(record.sizeBytes)]
      .filter((part) => part !== null)
      .join(' · '),
  }));
  const chosen = picked
    .filter((path) => !records.some((record) => record.path === path))
    .map((path): BackupChoice => ({ path, title: fileName(path), details: 'Chosen file' }));
  return [...chosen, ...remembered];
}
