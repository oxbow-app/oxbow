import { FileFilter } from '@core/ipc/app/file-filter';

/** The extensions SQLite databases usually have, for the open and save panels. */
export const DATABASE_FILE_FILTERS: readonly FileFilter[] = [
  { name: 'SQLite Database', extensions: ['sqlite', 'sqlite3', 'db', 'db3'] },
];
