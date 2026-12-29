import { FileFilter } from '@core/ipc/app/file-filter';

/** The open panel's file types for an import, every format first. */
export const IMPORT_FILE_FILTERS: readonly FileFilter[] = [
  {
    name: 'CSV, TSV, Excel or JSON',
    extensions: [
      'csv',
      'tsv',
      'tab',
      'xlsx',
      'xlsm',
      'xlsb',
      'xls',
      'ods',
      'json',
      'jsonl',
      'ndjson',
    ],
  },
];
