import { ImportPreview } from '@data-import/ipc/import-preview';
import { Separator } from '@data-import/ipc/separator';
import { TextEncoding } from '@data-import/ipc/text-encoding';

const COUNT = new Intl.NumberFormat('en-US');

/** Each separator as the summary says it: "with commas". */
const SEPARATOR_PLURALS: Readonly<Record<Separator, string>> = {
  comma: 'commas',
  semicolon: 'semicolons',
  tab: 'tabs',
  pipe: 'vertical bars',
};

const ENCODING_NAMES: Readonly<Record<TextEncoding, string>> = {
  utf8: 'UTF-8',
  utf16: 'UTF-16',
  windows1252: 'Windows-1252',
};

/** "1 row" or "3 rows"; "More than 1,000 rows" when the preview stopped before the end of the file. */
export function describeRowCount(preview: ImportPreview): string {
  const rows = COUNT.format(preview.sampledRows);
  if (preview.moreRows) {
    return `More than ${rows} rows`;
  }
  return `${rows} ${preview.sampledRows === 1 ? 'row' : 'rows'}`;
}

/**
 * What was found in the file and how it was read, from what the preview detected or was told:
 * "3 rows, 4 columns, read as CSV with commas in UTF-8".
 */
export function describeImportFile(preview: ImportPreview): string {
  const columns = preview.columns.length;
  const counts = `${describeRowCount(preview)}, ${COUNT.format(columns)} ${columns === 1 ? 'column' : 'columns'}`;
  return `${counts}, ${describeReading(preview)}`;
}

function describeReading(preview: ImportPreview): string {
  const encoding = preview.encoding === null ? '' : ` in ${ENCODING_NAMES[preview.encoding]}`;
  switch (preview.format) {
    case 'csv': {
      const separator =
        preview.separator === null ? '' : ` with ${SEPARATOR_PLURALS[preview.separator]}`;
      return `read as CSV${separator}${encoding}`;
    }
    case 'tsv':
      return `read as TSV${encoding}`;
    case 'excel':
      return preview.sheet === null
        ? 'read as Excel'
        : `read from the Excel sheet ${preview.sheet}`;
    case 'json':
      return 'read as JSON';
  }
}
