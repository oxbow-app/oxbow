import { ImportFormat } from './import-format';
import { Separator } from './separator';
import { TextEncoding } from './text-encoding';

/** How to read a file to import (Rust `import::ImportOptions`). */
export type ImportOptions = {
  /** `null` takes the format from the file's extension. */
  format: ImportFormat | null;
  /** CSV only; `null` detects it. TSV is always a tab. */
  separator: Separator | null;
  /** CSV and TSV; `null` detects it. */
  encoding: TextEncoding | null;
  /** CSV, TSV and Excel: the first row holds the column names. */
  headerRow: boolean;
  /** Excel only; `null` is the first sheet. */
  sheet: string | null;
  /** An empty value is `NULL` instead of an empty string. */
  emptyAsNull: boolean;
};
