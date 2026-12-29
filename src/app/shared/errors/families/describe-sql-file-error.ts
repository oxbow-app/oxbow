import { ErrorDescription } from '@shared/errors/error-description';
import { SqlFileError } from '@core/ipc/errors/sql-file-error';

/** The message for a `SqlFileError`, one case per kind. */
export function describeSqlFileError(error: SqlFileError): ErrorDescription {
  switch (error.kind) {
    case 'sqlFileMissing':
      return {
        title: 'The file isn’t there anymore. It may have been moved or deleted.',
        detail: null,
      };
    case 'sqlFileNotText':
      return { title: 'The file isn’t UTF-8 text, so Oxbow can’t open it as SQL.', detail: null };
    case 'sqlFileChanged':
      return {
        title: 'The file changed on disk since you opened it. Reload it or overwrite it.',
        detail: null,
      };
    case 'sqlFileIo':
      return {
        title: 'Oxbow couldn’t read or write the file. Check the disk and its permissions.',
        detail: null,
      };
  }
}
