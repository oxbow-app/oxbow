/** The formats a result exports to (Rust `export::ExportFormat`). `xlsx` is binary: files only, no Copy. */
export type ExportFormat =
  'csv' | 'tsv' | 'json' | 'jsonLines' | 'sql' | 'markdown' | 'html' | 'xml' | 'xlsx';
