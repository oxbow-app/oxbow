import { FileFilter } from '@core/ipc/app/file-filter';

/** What Restore's open panel offers: SQL scripts, plain or gzip. */
export const BACKUP_FILE_FILTERS: readonly FileFilter[] = [
  { name: 'SQL Scripts', extensions: ['sql', 'gz'] },
];
