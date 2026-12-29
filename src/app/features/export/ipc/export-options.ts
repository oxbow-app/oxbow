import { TableRef } from '@core/ipc/common/table-ref';

/**
 * Options of every export format (Rust `export::ExportOptions`); each format reads the ones that apply to it.
 */
export type ExportOptions = {
  /** CSV only. */
  delimiter: CsvDelimiter;
  /** CSV, TSV and Excel: the column names as the first row. */
  includeHeader: boolean;
  /** CSV, TSV, Markdown, HTML and Excel: NULL as the text `NULL` instead of an empty field. */
  nullAsText: boolean;
  /** JSON and JSON Lines: decimals as JSON numbers instead of strings (readers may lose digits). */
  decimalsAsNumbers: boolean;
  /** CSV and TSV saved to a file: start with a UTF-8 byte order mark, for Excel. Ignored when copying. */
  byteOrderMark: boolean;
  /** SQL only: the table the INSERT statements target. */
  table: TableRef;
};

/** The field separator of a CSV export (Rust `export::CsvDelimiter`). */
export type CsvDelimiter = 'comma' | 'semicolon';
