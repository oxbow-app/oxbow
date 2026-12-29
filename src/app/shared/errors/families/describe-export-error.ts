import { ErrorDescription } from '@shared/errors/error-description';
import { ExportError } from '@core/ipc/errors/ipc-error';

/** The message for an `ExportError`, one case per kind. */
export function describeExportError(error: ExportError): ErrorDescription {
  switch (error.kind) {
    case 'writeFailed':
      return {
        title:
          'The file couldn’t be saved. Check that the folder exists and that you can write to it.',
        detail: error.message,
      };
    case 'tooManyRows':
      return {
        title: `Excel holds at most ${error.limit.toLocaleString('en-US')} rows per sheet. Export to CSV instead, or narrow the query.`,
        detail: null,
      };
    case 'notText':
      return { title: 'Excel files can’t be copied. Save the file instead.', detail: null };
    case 'needsLoadedRows':
      return {
        title: 'Copy uses the rows already loaded. To export every row, save to a file.',
        detail: null,
      };
    case 'rowOutOfRange':
    case 'columnOutOfRange':
      return {
        title: 'The selection is no longer part of the result. Select the cells again.',
        detail: null,
      };
    case 'emptyTableName':
      return { title: 'Enter the table name the INSERT statements should use.', detail: null };
  }
}
