import { ErrorDescription } from '@shared/errors/error-description';
import { ImportError } from '@core/ipc/errors/ipc-error';
import { rowNumber } from '@shared/errors/row-number';

/** The message for an `ImportError`, one case per kind. */
export function describeImportError(error: ImportError): ErrorDescription {
  switch (error.kind) {
    case 'fileUnreadable':
      return {
        title:
          'Oxbow couldn’t read the file. Check that it’s still there and that you can open it.',
        detail: error.message,
      };
    case 'unknownImportFormat':
      return {
        title: 'Oxbow imports CSV, TSV, Excel and JSON files. Choose the format of this file.',
        detail: null,
      };
    case 'notUtf8':
      return {
        title: `Row ${rowNumber(error.row)} isn’t UTF-8 text. Choose another encoding, or save the file as UTF-8 and try again.`,
        detail: null,
      };
    case 'malformedRow':
      return {
        title: `Row ${rowNumber(error.row)} couldn’t be read. Check its quotes.`,
        detail: error.message,
      };
    case 'wrongValueCount':
      return {
        title: `Row ${rowNumber(error.row)} has ${error.found} values instead of ${error.expected}. Check the separator and the row’s quotes.`,
        detail: null,
      };
    case 'spreadsheetUnreadable':
      return {
        title:
          'The spreadsheet couldn’t be opened. It may be damaged or protected with a password.',
        detail: error.message,
      };
    case 'sheetNotFound':
      return {
        title: `The workbook has no sheet named “${error.sheet}”. Choose another sheet.`,
        detail: null,
      };
    case 'cellError':
      return {
        title: `Row ${rowNumber(error.row)}, column “${error.column}” holds the error ${error.error}. Fix it in the spreadsheet and try again.`,
        detail: null,
      };
    case 'invalidJson':
      return {
        title:
          'The file isn’t valid JSON. Oxbow reads an array of objects, or one object per line.',
        detail: error.message,
      };
    case 'notAnObject':
      return {
        title: `Row ${rowNumber(error.row)} isn’t a JSON object. Every row must be an object, such as {"id": 1}.`,
        detail: null,
      };
    case 'noFileColumns':
      return { title: 'The file has no columns to import. It may be empty.', detail: null };
  }
}
